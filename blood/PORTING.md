# Porting Carrel to Blood

Goal: the whole project in Blood. The Rust is the reference: in `crates/` and
`frontends/` until the switch, and after it in the tag `rust-final`.

Blood is pre-alpha. This port is written against 0.0.25.

## Rules

1. Behavior comes from the Rust source, read, never guessed. Port a module's
   tests with it, all of them, and say in the ledger if one could not be.
2. The invariant holds: positions are `u32` byte offsets into the display text.
   No row, column or width is stored in `core`, and `core` has `caps: []`.
3. Prefer a Blood package only where its behavior matches the Rust dependency.
   Otherwise port the dependency, with its license notice.
4. Generated tables come from a committed program, never typed by hand.
5. A module is done when its tests pass, `blood check` is clean and
   `blood lint` adds no warning. Compare with the Rust output where there is any.
6. Never weaken or skip a test to get a pass. Record the gap here.

## Blood notes

- `region` is a keyword. Closures are `{ a, b => .. }`, with no types.
- Closures passed down cannot be stored.
- Rust's saturating arithmetic must be written out: `+` and `-` trap.
- Integer conversions wrap silently, so clamp first.
- No file embedding: put data in `r##".."##` constants, as `generate` does.
- `const X = f()` runs at compile time and stops at 64 MiB. There are no lazy
  statics: build a table once in the program and lend it.
- `priv fn T.f` is visible in its own file only; tests need a free function.
- Array lengths are written as numbers, not constants.
- `std.text.lower` maps one character to one (`İ` differs from Rust). `eq_fold`
  folds Unicode (`ſ` equals `s`).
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
- `text == other` compares; a `match` on a `str` needs a `_` arm.
- Rust's `trim` and `split_whitespace` know Unicode space; `std.text`'s know
  ASCII only. `std.text.is_whitespace` agrees with Rust's for every character.
- `std.text.lines` drops a bare `\r` that ends the text; Rust's `lines` keeps it.
- Std's Unicode is 18.0, Rust 1.98's and unicode-segmentation's 17.0. So
  `is_alphanumeric` is true of 12,833 more characters, all new in 18.0.
- Std has graphemes but no word boundaries: use `carrel_core.diff.word_bounds`.
- `const` is not allowed in a function.
- A slice pushed into a list the caller owns is refused as `view_escapes` until
  the parameter is a `view str` and the push is `.to_owned()`. A slice of a
  `str` where an owned one is wanted takes `.clone()`.
- Two closures of one call may not both change the same local.
- A workspace member may not be a symlink.
- A failed `assert` traps: no `defer` runs, so a child process or a folder stays. An
  error that a test returns shows its tag only, so print the reason before failing.
- A test that hangs is killed after 30 s and says nothing. Give up earlier, or set
  `BLOOD_TEST_TIMEOUT_MS`.
- A verdict is remembered while the sources are the same. A test of something outside
  them, as a program on the disk is, needs `BLOOD_NO_VERDICT_CACHE=1`.
- The default of a struct's field is a closed value: `1 << 28` and `.Some(..)` are
  refused, a literal or a function that needs nothing is not.
- `\x9b` in a string is refused, as is all above `\x7f`: write `\u{9b}`, or bytes.
- A list's first number gives its type (`[1000u32, 1002]`), and a leading-dot variant
  in the first tuple of a list has none: write `Input.Usual`.
- `std.sys.ProcSys` starts a process with `posix_spawn`, in a new session and with
  signals as they were. Std has no pseudo-terminal: `program_tests` has nine C
  functions for that, in `ffi` of its package and nowhere else.
- Loops have no labels. A `for` over data to leave two deep wants a function.
- `out[a..b]` bound to a name cannot be written to; pass `mut out[a..b]` on.
- `std.bytes.store_*` want a `buf`; for a `Vec` or slice there is `store_*_slice`.
- Converting a number to the type it has is an error, and a shift's amount must
  have the type of what is shifted.
- A thread that has sent its last message may not be `is_finished` yet. Ask that
  first and then empty the channel, never the other way round.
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
- Only `main`, a test, or a package with an `ffi:` entry can `provide` a C
  service. A library names what it needs in a `pub bundle` and offers a
  `pub layer`; a program using that layer needs `ffi: Ffi { symbols: [] }` and
  `allow_ffi: true` on the dependency.
- `std.sys.Env` cannot be read on another thread: read it before spawning.
  `std.sys.Thread` is linear and cannot be detached: every one is joined.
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
- `Copy` over 64 bytes is a lint.
- `"$k"` on an enum prints `Key.Esc`, type and all.
- A `linear struct` must be consumed on every path out, `?` included; take it
  apart with `let S { a, b, .. } = move s`.
- A match guard on a payload that is not `Copy` is an unsupported construct:
  write `if x is .Some(v) && cond(v)`.
- Overwriting a linear field is refused: `std.mem.replace`, then end the old one.
- `defer x.end()` after a linear value is made lets `?` be used below it.
- `std.os.exit(code)` leaves without joining threads; a return from `main` joins.
- `std.sys.Signal` has no `WINCH`. Block it with `std.sys.ProcSys.sigmask`, before
  any thread is started, and read `std.os.EpollSys.signalfd` in the poller.
- A trap skips `defer`. `std.os.ExitCleanup` is what puts the terminal back on
  a trap, a crash or a signal. The library asks `needs { std.os.ExitCleanup }`,
  and the **program's own package must say `ffi: Ffi {}`**.
- `ExitCleanup` handles SIGQUIT by dying of it, which leaves a core file, so
  `term` takes that signal through `std.sys.Signals`. The watcher holds the
  signal back in the thread that opens it, and a thread started earlier still
  dies of it: `term.hold_signals` comes before the first (not on macOS yet).
- Returning a `const` byte array from the arms of a `match` is refused as
  `view_escapes`. Pass each to a function that returns something owned.
- A helper that returns a slice of its parameter's field is refused too: slice
  where it is used.
- A search loop is `let x = for .. { if .. { break true } } else { false }`.
- Regexes over text a document supplies: `regex`'s `pcre` and a port of
  fancy-regex do not agree on nested classes, `&&`, or where to give up.
- There is no `if let`: `if x is .Some(v) && ..`. A closure of no arguments is
  `{ => expr }`, and `return` in a closure leaves the closure.
- A `catch` arm is one expression. For more, `match try f() { .Ok(x) => .., .Err(e) => .. }`.
- After `errdefer close(move x)`, `x` cannot be moved again. Write
  `let .Ok(p) = try f() else { close; return }`.
- `for x in list` lends `x`: a `str` element takes `.clone()` to go in an array.
- A test helper `needs` a service and the test provides it. A layer that needs
  another cannot share a `provide` with it, and one service may not come twice,
  by a bundle neither: `RealDisk` brings a clock and more, so it stands beside
  single layers (`SystemFs`, `SystemStdio`), not beside `std.sys.Host`.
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
- A `std.sync.Channel` closes for good when its last `Sink` goes, and a later
  `send` or `try_recv` says so only in its result. Whoever owns a channel whose
  senders come and go keeps a sink too (`carrel_gtk.Crew`).
- `@derive(Clone)` is refused: whatever is not `linear` has `.clone()` already.
- `try` stands before a call or a block, not before a chain or an `is`:
  `(try f()).ok()`, `if (try f()) is .Ok(x)`, `let .Ok(x) = try f() else {..}`.
  It holds one failure type. For a call with several, `let x: Option<T> = try f()`
  drops them all.
- A pattern lends what it binds, and it cannot be `mut`. To change what an
  `Option` holds, take it out with `std.Option.take(mut x)` or `std.mem.replace`,
  change it, put it back. For one field: `.Some(T { field: v, ..move m })`.
- A closure whose parameter is a struct cannot be kept in a `let`: name a function.
- There is no `.expect` or `.unwrap`: `o ?? fail Why { .. }`, or `let .Some(x) = o
  else { return }`.
- `carrel_state.store.write_atomic` writes whole or not at all. Nothing needs a
  second one.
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
- A method that returns part of its argument says so: `-> [T] from { doc }`.
- `partition_point` is on slices: `v[..].partition_point({ x => .. })`.
- `if c { Option.None } else { .Some(x) }` has no type. Annotate the `let`; and
  for a value lent by reference, pass `.None` or `.Some(x)` at each call.
- `for i in 0..n` counts in `u64` unless a bound says otherwise: `0u16..n`.
- There is no `std.bytes.contains`: `std.bytes.find` gives the length when there
  is nothing to find.
- A `match` has no range patterns.
- A thread's entry may not capture, not even a callback parameter: pass the
  parameter itself as the entry, `Thread.spawn(move arg, work)`.
- `Channel` cannot go into a `Shared`. For many receivers, give each worker its
  own `ch.with_receiver({ r => r.share() })`. The refusal names `T0`, not it.
- A closed channel still hands out what is in it: to stop workers, a flag too.
- What a callback returns through a closure counts as a view of all that the
  closure captured: assign to a local declared outside it.
- `regex.Matcher` can be cloned and may cross threads.
- `std.sys.Threads.Denied` refuses every thread, for testing that path.
- A `let` may name a constant of a type: `pub const Style.CODE: Style = ..`.
- `regex.ucd.general_ranges` and its like give `hi` as the first character past
  the range, not the last one in it.
- `buf<T>`, which `regex` returns, is no slice and no `for` walks it: index it.
- A slow copy hides well: `text[a..b].clone()` in a check made once for each
  opener is quadratic. Time each new pass on a file that is all openers.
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
- `return f()` with a call that can fail must be `return f()?`.
- `catch` arms for a failure that the callee cannot raise are refused.
- `[a ?? "", ..]` borrows from `a` for as long as the array lives: write
  `(a ?? "").clone()`.
- `if`/`else` arms that mix a `view str` and a `str` need views on both sides.
- A closure kept in a `let` or a `fn(T) -> R` parameter captures nothing. Write
  the parameter `f: T -> R` to accept one that does.
- `==` on an enum needs `@derive(Eq)`; matching needs nothing.
- `.clone()` of a `view str` is a view still; `.to_owned()` owns its bytes.
- A function type forwards `fails E`. It cannot name a failure or `needs`: hand
  down `() -> std.Result<T, E>`.
- A tuple is no default for a field: call a function that returns it.
- A closure whose parameter the callee moves is written `{ move x => .. }`.
- `x ?? y` on a field borrows it: clone first.
- std cannot change the working folder of the program itself, only of one that
  it starts.
- `priv` names a file only for methods. A `priv fn`, `const` or `struct` still
  collides with one of its name in another file of the namespace.
- `std.bytes.of_str` gives a `Vec<u8>`, not a view.
- A character literal is not a `std.text.Char` inside an action: write
  `.Char(std.text.Char('a'))`. One from `s.chars()` is.
- `app.note ?? ""` cannot be returned as a `str`: write out the two arms.
- A temporary folder has random letters in its name. A test that types letters
  where whole paths are searched must type one that no such name holds, as `é`.
- `Show` prints `Pane.Notes` where Rust's `Debug` prints `Notes`.
- `std.text.fmt_f64_fixed_ties_even(x, n)` prints as Rust's `{:.n}`.
- `blood build` makes a program for a recent processor (AVX2 on x86-64), which
  stops with "illegal instruction" on an older one. Set `BLOOD_CPU=generic`.
- `blood test NAME` runs whatever *depends on* NAME, not NAME alone, and refuses
  more than 500 tests without `--all-reaching`. A bare `blood test` runs all.
- `blood lint` exits 1 on a warning and 0 on advice alone.
- Blood takes a versioned `clang-23` on PATH before `clang`. `BLOOD_CC` names one.
- `blood pkg fetch` wants `git`, whatever is in `package.lock`. Without a network:
  a copy of the package cache, `BLOOD_PKG_CACHE`, `BLOOD_OFFLINE=1` and
  `--frozen`.
- `blood` fetches the version that `workspace.blood` pins and runs that one.
  `BLOOD_TOOLCHAIN=local` holds it to the one at hand.
- There is no toolchain for an Intel Mac, and what is built on a Mac wants macOS
  15.0 unless `MACOSX_DEPLOYMENT_TARGET` says less (14.4 at least).
- A release build is stripped, and the same to the byte when made again with the
  same Blood, Clang and C library.
- The programs are not position-independent (rpmlint says so). Blood has no
  option for it that we found.
- GTK 4.14 tells a controller that a drag left whatever its phase is, so phase
  "none" does not silence one. Run the window test on the oldest GTK too: a second
  drop on the window aborted there, and not with 4.22.
- Tests that expand `~` see the home of whoever runs them. Hand the folder in.
- An element of a loop cannot be lent in two parts, `f.app.on_resize(mut f.words)`:
  `aliased_call_arguments`. Give it a method.
- A `[..]` literal has `for` and no `.contains`, `.iter` or `.extend`.
- `u16` has no `saturating_sub`: `carrel.layout.less16` and `plus16`.
- A comprehension has one `for`.
- `std.text.trim` gives a view of its argument where a view is wanted, so what it
  got must have a name: `let l = s.replace(..)`, then `trim(l)`.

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
- A walk on another thread (a `carrel_state.Job`) must be ended, and ending waits for
  the folder being read. Rust drops the receiver and does not wait.
- `Job` is a search on a thread: backlinks, grep, tags. Blood joins every
  thread, so a search nobody wants is let go in two steps: `leave` sets a flag
  and returns at once, and `end` waits for the thread. Call `end` when `is_over`
  says that it will not wait. Every worker looks at the flag before each file,
  so it ends within the file it is in, at most 4 MiB. A walk looks at each entry.
  A read stalled on a dead mount holds `end`, never `leave`.
- `in_order` (`crew.blood`) shares files among threads and hands on what they
  find in the files' order. It reads at most 256 files past one that stalls.
- Four defects of the Rust stay in the Rust and are fixed here (owner decision,
  2026-12-29). Do not port them back to make a comparison agree:
  - The user's global git ignore file (`core.excludesFile`) hides documents
    there. Here it is never read, so a walk needs no environment.
  - A FIFO named `.gitignore` hangs the Rust walk; here it is passed over.
  - `\textcolor{#aébcd}{x}`, a color cut inside a character, stops the Rust
    program; here the formula shows as its source.
  - The filter of a search across files passes over some files that match; see
    `source_filter_tests` and `grep_tests`.
- One known difference: a bad rule in an ignore file above the root counts as
  one unreadable entry in Rust and as none here. The files found are the same.
- Letter case follows Unicode 17.0, as Rust 1.97 has it, not Blood's 18.0. When
  the Rust side moves on, change `cased.blood` and `quoted_data.blood` with it.
- `tools/state-oracle/run.sh WORK 20` compares the page of HTML, the filter,
  places, titles, backlinks, grep and tags with the Rust, on the documents of
  `core/tools/document-oracle` and on random trees. `golden.py WORK` rewrites the
  golden tests.
- `tools/state-oracle/speed.py WORK` times 28 searches of 6,500 files (70 MB)
  against the Rust, after `build.sh WORK`. Run it after any change to
  `source_loose.blood`, `grep.blood` or `crew.blood`. One letter that fills the
  cap, or a sign that any entity may stand for, takes what the Rust takes, give
  or take 2 ms; every other search takes less, and two common words about a tenth.
- The source filter's loose pass is a machine of its own (`source_loose.blood`),
  not the Rust's regular expression, on which `regex` took 0.4 microseconds a
  byte. The expression is kept in `source_loose_tests.blood`, which holds the
  machine to it. A new kind of hidden text goes in both.

## Where the port differs on purpose

- `carrel-gtk --version` answers. The Rust says that it knows no such option.
- `latex`: `math.tex` was tried first and does not match. It knows 381 fewer
  bare commands and gives twelve others another character, so the part of
  pulldown-latex that carrel reads is ported.
- A link from a document to itself reads its pictures again, and a failure is
  said again. The Rust takes the document for the one it had, and shows each
  picture one row high.
- When the words of a search over files change, what the old search still finds is
  dropped (`Grep.turn`). The Rust takes it for another 150 ms, into the new
  list, where it stays.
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
- `source_filter`: some files that the Rust passes over although the reader
  finds the needle in them are passed here: a tag that wraps inside a quote, a
  needle holding a character no screen draws, a wikilink's target with a `]` in
  it, a definition's label with a wikilink in it, a comment holding the closer
  of a script left open, a table row that ends in a bare `\r`, a line that
  starts with one after indented code, which both parsers lose, a wikilink whose
  `|` is inside code, a formula or an image, which is then shown whole, and a
  script or comment left open in a `<? .. ?>`.
- `grep`: a search that found its 500th file with others unread says that it
  stopped. The Rust sometimes says so and sometimes not, when none of the
  others matches, by how far its workers have come.
- `links.spawn_under`: a file under the near folder is not counted as unread
  when the rest of the root is walked, so a search that read everything and
  found exactly the cap does not say that it stopped. The Rust says so.
- `images`: files that the Rust's decoder panics on, after which no picture of the
  document arrives, are refused by themselves. They are PNGs whose palette's
  length is not a multiple of 3, JPEGs with a color plane finer across than the
  brightness, and animated WebPs with a frame that is not of its stated size.
- `images`: JPEGs with more than 100 scans, and WebPs whose code tables would
  take more than 64 MiB, are refused. The Rust has no such limit.
- `images`: a cell is taken to be at least 1 pixel. The Rust divides by zero when
  a window reports fewer pixels than cells.
- `images`: a picture's number to kitty counts up from the program's choice. The
  Rust draws a random one for each.
- `term`: SIGTERM, SIGHUP and SIGINT put the terminal back and then kill the
  program, so a parent sees the signal. The Rust catches them and exits with
  128 + n. A shell shows the same number for both.
- `term`: leaving is a synchronized update of its own, and so ends one that a
  signal cut short. The Rust sends the end alone, and on signals only.
- `term`: SIGWINCH is read from a `signalfd`. Where there is none, on macOS, the
  size is asked for every 50 ms, and a burst that ends at the old size within
  that time goes unseen.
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
- `grep.Views`, the math views kept from one search to the next, are the
  program's to make, lend to each search and release. The Rust has a global.
- `tags.Group.docs` holds places in `Index.tagged`, not references.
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
the Rust, and `golden.py WORK` rewrites the golden tests. `term/tools/smoke/program`
is a small program for what the reader cannot be made to do on a real
pseudo-terminal, as a trap: `blood test --tag built -k terminal` tries it.

## The terminal app (`carrel/`)

Who owns what. Everything is a plain value; the event loop owns what the table
names and lends it down, and nothing below it keeps a view of another's.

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
- A frame: `carrel.render.draw(app, theme, mut words, mut tokens, mut highlighter,
  mut pictures, mut frame, mut painted)`, `frame` being `Screen.frame` after
  `begin`. `App` is lent to be read, so paint cannot change state. It needs
  `carrel_state.Disk`: a refused picture's folder is resolved, and a file list
  says how long ago. What it finds out goes into `Painted`: `targets`, which the
  loop hands back as actions, and `links`, settled, for `Screen.finish`, which
  also declares the wide cells. What the Rust calls `OscLink` is `term.Link`,
  and `Painted.sent` is kept by `Screen`.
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
- `keys`, `theme`, `render`, `dispatch`, `pointer`, `start`, `resize` and
  `main_loop` may name `term`.
- `Action` is `.Do(Intent)` or an action of the terminal's own. The Rust has one
  flat enum and two conversions of 110 arms; here the types say the same.
- `layout.Row` is the core's row with `kind`, which can also be `Decoration`.
- Seams. A pure file that wants a piece of `App` takes that piece: `setting_lines`
  takes a label and a value, not a `SettingsRow`.
- `App` is one type in many files: `app.blood` (the type, the constructors),
  `app_open`, `app_reload`, `app_geometry`, `app_read`, `app_folds`,
  `app_links`, `app_marks`, `app_panes`, `app_copy`, `app_input`, and `update`
  in `app_update` (overlays and settings), `app_reader` and `app_home`.
- `carrel.app.update(mut app, mut words, action) -> Outcome` is all a loop calls
  to act, and `carrel.dispatch.key_action(mut keys, app, mut words, press)` says
  what a key means, on the page and on the list.
- What each kind of loop work reads and sets in `App`. After setting anything
  that has a height, call `App.relayout`.

  | Work | When | Sets |
  |---|---|---|
  | start | once | `library_root` (`direct_open_root`), `config_dir`, `state_dir`, `cache_dir`, `launch_dir`, `cwd`, `user_home`, `font_px`, `image_kind`, `theme_name`, and the settings from the config |
  | outboxes | after each action | takes `clipboard`, `theme_cycle`, `goto_home` |
  | scan | `home.scanning`; when `home.root` moves; again by `clocks.rescan_pause` | `Home.push_many`, `finish_scan`, `begin_rescan`, `abort_scan` |
  | grep, backlinks | `home.query`; `backlinks` | `home.hits`; `backlinks.rows` |
  | tags | `tags` is `.Wanted` | `tags` to `.Ready`, then sends `HomeOpenTags` |
  | reload | the file's time moves | `App.reload`; a watcher sets `sibling` by `newest_sibling` |
  | pipe | text arrives | `piped`, then `reload_from`; `streaming`, `pipe_stop`, `announce_pipe_stop` |
  | images | `carrel.images.sync_key` moves | `image_dims`, `image_errors`, from `plan` or `plan_consented` |
  | diagrams | `parses` moves | `diagram_art`, `diagram_refused`, from `carrel.diagrams.plan` |
  | clock | `auto_read`; a drag at an edge (`drag_edge`) | sends `AutoTick`, `DragScroll` |

- Decoding, protocols and threads of images are `blood/images`; `App` knows an
  image by its size in pixels (`image_dims`) or by why there is none.
- `App.home` is always there and means nothing unless `has_home`: behind a
  document it waits as it was left, where the Rust has `home_stash`.

- The program is `program/`, one `main` that calls `carrel.command.run(args)`. It
  is a package of its own because of what the linter asks beside a `main` (see
  `unwired_export` above). `command.blood` is `main.rs` without its screens.
- `carrel.stream.spawn` reads a pipe on a thread for the reader. A thread cannot
  be detached here, so it polls every 50 ms to see whether the reader has left.
- `src/pages.blood` (the usage text, the tutorial, the version) comes from
  `generate pages`, and `--check` says whether it is current;
  `src/quoted_table.blood` comes from `tools/gen_quoted.rs`.
- `tools/app-oracle/run.sh WORK` compares layouts, keys, printed text and the two
  programs with the Rust, and plays scripts of keys and clicks to both `App`s.
  `compare_app.py WORK FILE.arc N` cuts script N down to what still differs.
- `against.sh WORK` runs the Rust's own tests of its program (`stdin.rs`,
  `command_line.rs`, `input_edges.rs`, `terminal_output.rs`, `pty.rs`) on the
  Blood one: all 83 pass. Their ports are in `program_tests/`, and this goes with the
  Rust.
- On 1 MB of mixed Markdown (`appdump time FILE`, `blood-dump time FILE`) a
  resize takes 8 ms to the Rust's 6, a fold 9 to 7, a reload 30 to 30, a letter
  of a search 0.3 to 0.4, and a move under a microsecond on both.
- A golden script is one that says the same from two folders with different
  names, since the picker looks for letters in the whole path.

- `carrel.omarchy.read` takes the file's bytes. The caller finds the file and
  reads it with `carrel_state`'s `read_regular`.
- `blood run -- check-discipline` holds the list of pure files to the rule, and
  follows every name in them on to the files behind it.

### Drawing

| File | What it paints |
|---|---|
| `render` | `draw`: which screen, in which order, and the links read back at the end |
| `render_page`, `render_row`, `render_table` | the blocks in view, one row of one, and what is drawn on a table and a frontmatter card |
| `render_status` | the status row, the hints, the heading bar, the menu |
| `render_panes`, `render_peek`, `render_overlays` | the cards over a screen, the footnote's box, the image viewer and the notes |
| `render_home` | the file list, its preview and the folder chooser |
| `render_parts` | what the others are made of |

- A painter asks `App`, `layout`, `home`, `menu` and `peek` where a thing is, the
  same functions that turn a click back into it, and works nothing out anew.
- A color comes from `Theme` only. A cell changes by a new style laid over it.
- Paint in the Rust's order: a style laid over a cell adds to its modifiers and
  takes none away, so another order gives another cell.
- What lies over the page first clears its whole area with `Buffer.cover`: the
  cells are new ones, with the style given and nothing of what was there. A
  painter of a pane does not think of the page. Hover and the scrim come after
  and only add.
- A target's layer says what is on top. A pane first registers its whole
  rectangle as `.Absorb`, so that no click falls through it.
- The links are settled last, from the finished frame (`term.settle_link`): what
  an overlay covers is no link, and each keeps the style that its cells got.
- `draw` never traps on a frame of another size than `App` was told, as in the
  moment between a resize and its layout. The Rust panics there; see below.
- The status row gives `carrel.status.row` the window's width less 2, for the
  menu's button and a blank, and less 5 while the lamp is folded onto it.

Tests look at a frame through `carrel.frames` (`frame_tests.blood`): `shot(mut rig)`
draws, and `Shot` finds words, styles and what a click does.

The oracle draws after each step of a script that has a `look` line, and says
every cell (character, colors, modifiers, the width it declares), link and click
target. `FRAMES=1 scripts.py` makes such scripts: `paint` changes the palette,
`f W H` draws at a size the app was not told, `refuse` and `pic` are pictures.
`compare_app.py` counts as "lost to the Rust" a script in which the Rust panics or
its numbers wrap round. The golden frames leave out the file list, since it shows
the folder's path; its hand-written tests and the oracle cover it.

Blood shows two things otherwise than the Rust, on purpose (the next list). For
the comparison `oracle_cover_tests.blood` puts them back: it draws layer by layer
and works out what the Rust's cell must be from ours and the one beneath, by the
Rust's rule, so every cell is still compared exactly. It also draws over a frame
full of a color and attributes that no style has, and a cell of an overlay that
keeps one says `leak`. `blood-dump app` says these frames, `blood-dump shown` the
ones a reader sees, which are what the golden frames hold.

On 1 MB of made-up Markdown at 120 by 40 (`time`): the first frame
takes 1.5 ms (the Rust 19 to 24), one drawn again 0.12
(0.3 to 0.4), a page not seen before 0.28 (1.4 to 1.8), and one with 88,000
matches 3.7 (2.8 to 5.3).

Seen in the Rust, and not kept:

- The modifiers of the page show through a pane. A row of the help sheet over a
  link is underlined where the link was, over `~~gone~~` struck through, and
  the notes stand on the lines of a highlight. `Buffer::set_stringn` and
  `set_style` add modifiers and take none away. Where a style leaves a color to
  the terminal the page's color shows through as well: the folder chooser, the
  margin of the notes, and all panes without color.
- The rows between groups of a menu, and those that cannot be picked, have the
  page's background, not the menu's. Here they have the menu's. Without color a
  row that cannot be picked is dim, or nothing would tell it from the others. The
  lit row keeps the page's plain background: that band is what marks it.
- A frame shorter than `App.rows` panics in the status row or the hints, and a
  narrower one gives the info card a target past column 32,000.
  The oracle draws at such sizes. By the code, a window that changes just before
  a draw would do it; that was not tried in the real program.

### The loop

`main_loop.blood` owns the terminal and all that is not `App`: it alone waits,
paints and starts work. The page and the file list share it, where the Rust has
one loop for each. A turn is: take in what the background has; paint; wait, if no
input is left over; act on one event; let time pass. One event a turn and a frame
after each, for what a click means depends on what the one before it did.

| File | What |
|---|---|
| `start` | the surroundings, the config and the notes at the start; builds the `App` |
| `pointer`, `clocks`, `resize` | clicks, wheel and drags; auto-reading, edge drags and pauses; the debounce. Pure, the time handed in |
| `errand` | one kind of background work, of which only the latest is wanted |
| `scanning`, `searches`, `nearby`, `glance`, `art`, `pipe` | the walk; grep, tags, backlinks; the open file and its folder; previews, titles and resume rows; diagrams and pictures; the pipe |

- Background work is a value with a `turn(mut app, ...)` that looks at what `App`
  wants. It is told to stop with `stop` and joined with `end`. After a `Done`,
  `leave` the errand: its thread ends a moment later, and that is no failure.
- A worker that is told to stop must still answer whoever waits for it. In
  `in_order` one that did not left the others, and the program, waiting for ever.
- On the way out the terminal is given back first, then every worker is told to
  stop. If one has not ended, `std.os.exit` leaves without joining it: a diagram
  or a dead mount takes longer than anyone waits. Workers only read.
- Pictures and diagrams are asked for by `App.parses` too. The Rust goes by the
  path alone, so a file opened twice in a row comes without its pictures.
- What a walk sends while a document is open waits for the list. The Rust drops
  it, and the list comes back short until the next walk.
- Going to the file list from a document opened by name stays in one terminal
  session. The Rust leaves the alternate screen and takes it again.
- SIGTSTP gives the terminal back and SIGCONT takes it again. The Rust does
  neither, and leaves the shell in raw mode.
- The Rust's `a_decode_that_never_answers_shows_an_error` has no counterpart: a
  thread that traps ends the program here, and one that does not start says so
  by `News.Failed`.
- `tools/loop-oracle/sessions.py WORK SEED COUNT` plays random sessions to both
  programs and compares screens, links, what was copied, the files they wrote and
  how they ended. `leaving.py WORK` checks every way out and what is sent for
  pictures by terminal, times quitting under load, and measures what both cost.
  Both shut the programs in a root of their own: a random `/` in the folder
  picker walks the whole disk. Two runs with the same WORK and SEED share a
  folder and spoil each other.
- While something lies over the page `sessions.py` compares only the text, since
  the looks there differ on purpose (see "Drawing"), and it counts those screens.
  The app oracle is what holds those looks to the last bit.
- Some sessions are known to differ, as `FIRST=75 sessions.py WORK 9201 1`: a picture
  of 2 by 53 pixels, and a window that grows from 18x9 to 80x24 under a note
  being written. The Rust goes on with the 1 row the picture had, Blood gives it
  the 4 that both give it when opened at that size.
  `FIRST=44 sessions.py WORK 9301 1` looks like the same.
- Once in some 300 sessions (9302, 55) Blood went on showing a result for `#`
  under the words `#?`. It did not come again. Read from the code, in both
  programs: what the old search still sends while the new words stand their
  150 ms is put onto the list that typing emptied, and nothing takes it off.
- On a page, idle and scrolling cost the same processor time as the Rust, with
  half to two thirds of its wake-ups. Idle on a list of 4,000 files it is 6 ms a
  second to 4.
- A 1 MB page needs little more memory than in the Rust (MB, `leaving.py WORK 5`;
  a page of a few lines takes 6.3 here and 5.2 there):

  | 1 MB of | opened, Rust | Blood | after a reload, Rust | Blood |
  |---|---|---|---|---|
  | prose | 11.2 | 12.7 | 24.2 | 13.5 |
  | tables | 12.7 | 13.9 | 30.0 | 14.4 |
  | code | 17.6 | 9.5 | 19.6 | 9.9 |
  | Chinese or Japanese | 8.8 | 10.1 | 14.3 | 10.8 |
  | lists | 17.6 | 18.3 | 38.0 | 19.7 |

  It was 10 to 49 before a reload. Most of that was the allocator's: a parse
  takes several times what the document is kept in, and glibc keeps what is
  freed. So `clocks.Tidy` calls `std.mem.trim_heap` once it has been quiet for
  half a second (at most 1.5 ms). The rest was room that lists had grown by, which
  `document.fitted` gives up at the end of a parse, and links held in every
  event, now in a box (events of 48 bytes, not 104).
- Quitting while an endless pipe streams in waits for the parse that runs: 0.26 s
  in the middle and 0.8 at most (the Rust 0.23 and 0.7). It was left so. A key
  is read by the loop, the parse is one call into `core`, which has no effects
  and so cannot be told to stop, and nearly all of the wait is that call. Only a
  parse on a thread would bound it: `reload_from` in two halves, with every key
  between them acting on a document about to be replaced.

## Pictures in the terminal (`images/`)

| Files | Port of |
|---|---|
| `png inflate`, `gif lzw`, `jpeg*`, `webp* vp8*` | `png`, `gif`, `zune-jpeg`, `image-webp`, as `image` 0.25.10 uses them |
| `picture resize decode` | `image`: samples kept as in the file, limits, `thumbnail`, `resize` |
| `fit protocol slot half_blocks kitty sixel quantize iterm2 png_write` | `ratatui-image` 11.0.6, `icy_sixel`, `quantette` |
| `pictures`, `plan` | `carrel/images.rs` and `Images` in `main.rs`, without `App` |

- Blood's own `image` package was tried on the crates' test files and on 10,000
  damaged ones of each format. It never crashed, but it reads 16-bit PNGs, most
  JPEGs and a few GIFs and animated WebPs as other pixels, and refuses many
  damaged files that the Rust shows in part. So all four decoders are ported.
- Pixels, refusals and their words, and every byte sent are the Rust's. To keep
  it so, do not tidy the order in which a decoder reads and checks.
- `left` is asked after every row or so. A decoder must neither trap nor ask for
  memory by what a file claims: sizes are checked against `decode.blood`'s limits
  before anything is made.

### The seam

The loop owns one `Pictures`, the port of `Images`, beside `App`:

- Start: `Pictures.new(Picker.from_env(font_of(cols, rows, px_w, px_h), get), id)`.
  The size comes from the window's report (`TIOCGWINSZ`). The terminal is never
  asked through its input. `App.font_px` is the picker's font, and `--doctor`'s
  words are `Protocol.name`. Inside tmux an iTerm2 picture needs `tmux set -p
  allow-passthrough on`, which ratatui-image runs by itself; here `main_loop`
  runs it once, if the picker says `tmux`.
- `sync_key`, `plan` and `plan_consented` are in `carrel.images`, on
  `local_requests` and `judge`. A key like the last means nothing to
  do. On a new one: `restart(judged.inside, DecodeCaps.for_terminal(cols × font
  width))`, which never waits. If only the count of consents moved: once
  `is_busy` is false, `add(…)`, which keeps the pictures and pays out of what is
  left of the budget. Leaving for the home screen: forget the key and nothing
  else, as the Rust does.
- Every turn: `for n in pictures.poll()`. `Arrived` goes into
  `App.image_dims`, `Failed` into `App.image_errors` and the note, as
  `"${shown(path)}: $why"`; then lay out once if anything arrived. `rows_for`
  is the height a picture gets. Poll at the pace of a scan while `is_busy`.
- Paint: `paint(block, area, mut frame)`, false when it is not there. The
  rectangle is the Rust's: `x + indent`, the rest of the width, and as many rows
  as are left of the block below the top of the screen. A picture partly
  scrolled away is fitted into those, and so gets smaller; that is the Rust's
  way too. The full-screen view calls the same with its own rectangle.
- `outside_where`, `outside_question`, `outside_note`, `SHOW_OUTSIDE` are the
  words over a refused picture. `outside_where` takes `carrel.plain.shown`.
- At the end: `end`.

Blood joins every thread. `restart` and `clear` tell the old worker to stop and
keep it; `poll` joins it when it has ended, so the loop never waits. `end` does
wait: a decoder asks `left` at least every 10 ms on usual files, and every 160 ms
at worst on the largest the limits let in (48 million pixels).

Drawing at a size is done in `paint`, on the loop, as in the Rust. For 200 by 60
cells from a 1600 by 1200 file that is 2 ms for half blocks, 20 for kitty, 45 for
iTerm2 and 110 for sixel (the Rust: 7, 15, 15 and 68), and nothing until the
place changes. There is no resize worker, for the Rust has none.

`images/tools/oracle/run.sh WORK [CORPUS...]` compares all of it with the Rust, and
`golden.py WORK` rewrites `golden_tests.blood`.

### The finished program, from outside

`program_tests/` starts the program as a script or a person would and reads what it
writes. `blood run -- test`, in the root, builds it and runs them, and `test --program` does
only that. By hand: `CARREL_PROGRAM=/whole/path blood test --tag program`; without the
variable, or with a file that is not there, every one of them fails. So a bare
`blood test` fails too: add `--skip-tag program --skip-tag window --skip-tag built`.

- `harness_tests.blood` starts it with `posix_spawn` in a session of its own, on pipes or
  on a pseudo-terminal, with seven variables and a folder of its own and no
  other `HOME`. All of the package is `_tests` files: its caps are `test_caps`, nothing is
  built with it, and `check-discipline` holds it to both.
- `screen_tests.blood` is a small terminal of the tests' own, and shares nothing with
  `term`. `shows` looks at that screen, `writes` at every byte there ever was.
- Nothing sleeps. A test waits for what it wants to see. Where there is nothing to see,
  `frames(3)` waits for three more frames, by which the program has acted on every key
  before them. Say what only the thing waited for shows: “copy” was also in “copying”.
- A resize forgets the test's screen, so what is seen next was painted for the new size.
  The program drops a click until that frame is out, as the place it meant is gone.
- `check(..)?`, never `assert`: that traps, runs no `defer`, and leaves the program behind.
- The test holds the program's side of the terminal open. Linux forgets its mode when the
  last one closes it, and a program that left it raw looked innocent.
- A signal that ends the program shows as 128 and its number. It has died of it, except
  for SIGQUIT and a closed terminal, where it exits by itself.
- Ctrl-Z is no stop, for the terminal is raw; only `kill -TSTP` is. The kernel stops
  nobody in a session without a shell that has jobs, so that test runs one.

On macOS three of these do not run (`@target(os: "linux")`): names that are not UTF-8,
which its file system refuses, a full disk, as it has no `/dev/full`, and a stop that is
gone on with, as its `sh` says nothing of a stop. Nor do five of the tests of the code, for
such names. `ulimit -v` does nothing there either, so the endless pipe is seen to be cut
and not to fit in 4 GB.

#### On macOS

The gate passed on a Mac on 2027-01-01. Tests of names that differ only in case want a disk
that tells case apart, so put `TMPDIR` on one (`hdiutil create -fs "Case-sensitive APFS"`).

- `kqueue` refuses `/dev/tty` with EINVAL. With a document piped in, keys come from the
  standard output, which is the terminal.
- It numbers its errors otherwise from 35 on, and 11 too. `carrel_state.os_fault` takes
  this system's number. A literal one is a mistake.
- A terminal has no size to set until its other side is open. Files that `posix_spawn`
  opens do not give a new session its terminal; the shell has to open it again.
- When a session ends, its terminal is taken from everyone, and has no mode to ask for.
- There is no `O_PATH`, so a folder that may not be listed is not passed through to a
  picture in it.
- A call that only Linux has must be behind `std.os.linux()`; a check made when running
  does not let it compile.

The 83 tests of the Rust that ran its program. Here **P** is `program_tests`, and **C**
is `carrel/src/command_tests.blood`, which asks the same of the same code in-process.

| `pty.rs` (51) | Now |
|---|---|
| `dumb_terminals_read_without_control_sequences` | P: a dumb terminal is written no control sequence |
| `a_piped_document_enters_the_tui_and_leaves_it` | P: a document piped in is read at the terminal |
| `a_slow_producer_streams_into_a_live_reader` | P: a slow pipe is read while it comes |
| `dash_on_a_terminal_refuses_with_a_note` | P: a dash on a terminal is refused |
| `the_reader_enters_the_alternate_screen_paints_and_leaves` | P: the reader takes the screen and paints and gives it back |
| `auto_read_drifts_to_the_end_without_a_resize`, `auto_read_drifts_in_a_document_opened_from_the_file_list` | P: auto-read drifts to the end by itself |
| `a_signal_still_hands_the_terminal_back` | P: a signal ends it with its number and the terminal given back |
| `closing_the_terminal_ends_the_reader_without_an_abort` | P: a closed terminal ends it |
| `every_frame_is_bracketed_in_a_synchronized_update` | P: every frame is in a synchronized update |
| `the_home_screen_survives_a_pty_round_trip_too` | P: the list takes the screen and gives it back |
| `the_picker_opens_on_the_directory_the_command_was_run_in` | P: the picker opens on the folder the command was run in |
| `search_results_read_as_a_document_end_to_end` | P: what a search found is read as a document |
| `tags_are_read_in_the_background_and_open_as_a_document`, `tags_open_from_inside_a_document_too` | P: tags are read in the background and open as a document |
| `a_document_written_beside_the_open_one_is_announced` | P: the same name |
| `a_path_pasted_onto_the_file_list_opens_it` | P: a path pasted onto the list opens it |
| `the_tutorial_wears_the_readers_settings` | P: the tutorial wears the reader's settings |
| `a_line_on_the_command_line_opens_the_document_there` | P: the same name |
| `the_command_line_corrects_a_slip_and_finds_the_newest_document` | P: the same name |
| `a_file_created_while_the_home_screen_is_up_appears_on_it` | P: a file made while the list is up appears on it |
| `the_reader_wears_the_desktop_palette_and_follows_it_when_it_changes` | P: the reader wears the desktop's palette and follows it |
| `version_flag_prints_the_version_and_exits_zero` | P: the version is printed and is a date; that it is the right one, C: a pager's flags… |
| `the_man_page_documents_every_key_the_help_overlay_does` | `scripts/man_page.blood` |
| `completions_and_man_page_cover_every_flag_in_usage` | `scripts/packaging.blood` |
| `the_conformance_corpus_survives_a_pty_round_trip` | P: a document with every construct is read from its top to its end |
| `a_drag_released_on_a_blank_row_still_copies_the_text_it_crossed` | P: a drag that ends on an empty row copies what it crossed |
| `a_drag_held_on_the_status_row_scrolls_and_copies_what_was_off_screen` | P: a drag held on the status row scrolls and copies what was off the screen |
| `a_right_click_opens_a_menu_and_a_click_on_a_row_acts` | P: a right click opens a menu and a click on a row of it acts |
| `the_launcher_opens_the_global_menu_with_a_left_click` | P: the launcher opens the global menu |
| `a_motion_report_lights_the_button_under_the_pointer` | P: a button lights under the pointer |
| `the_hyperlink_pass_repaints_links_in_the_themes_own_colour` | P: a link keeps the color of the theme |
| `the_path_row_walks_the_directory_tree` | P: the path row walks the folders |
| `a_tag_in_a_heading_opens_the_tags_page_instead_of_collapsing_it` | P: a tag in a heading opens the tags and does not collapse it |
| `the_home_icon_leaves_the_reader_for_the_file_list` | P: the house leaves the reader for the list |
| `live_resize_preserves_search_selection_notes_and_menu_input` | P: a window that changes keeps the search and selection and note and menu |
| `a_scroll_key_reads_on_in_a_long_footnote_box` | P: a key reads on in the box of a long footnote |
| `an_empty_file_accepts_reader_keys_and_exits_cleanly` | P: an empty file takes every key |
| `following_a_file_shows_text_appended_by_another_process` | P: following a file shows what another program adds |
| `malformed_piped_bytes_remain_readable_and_the_terminal_is_restored` | P: malformed bytes on a pipe stay readable |
| `home_keeps_the_session_from_file_tutorial_and_pipe_entry_points` | P: home keeps the session from every way in |
| `a_second_enter_shows_an_image_from_outside_the_folder` | P: a second enter shows a picture from outside of the folder |
| `a_press_on_prose_like_alt_text_names_the_file_and_opens_nothing` | P: a press on alt text like prose names the file and opens nothing |
| `what_links_here_finds_a_sibling_of_a_file_named_bare`, `what_links_here_answers_in_a_document_opened_from_the_file_list` | P: what links here finds a neighbor |
| `two_readers_on_one_document_keep_each_others_bookmarks_and_notes` | P: two readers of one document keep each other's bookmarks and notes |
| `a_config_or_positions_file_that_is_not_read_is_said_once_at_startup` | P: a config or positions file that is not read is said at the start |
| `a_dead_link_is_struck_in_a_file_named_bare` | P: a dead link is struck through in a file named bare |
| `render_names_local_files_only_to_a_terminal` | P: the same name |
| `an_idle_reader_does_not_resend_its_hyperlinks` | P: an idle reader does not write its links again |
| `every_pty_test_skips_where_script_is_missing` | none: `script`(1) is not used, and nothing skips |

| `command_line.rs` (13) | Now |
|---|---|
| `a_file_name_that_is_not_utf8_opens_and_is_named_escaped`, `a_file_name_that_is_not_utf8_opens_in_the_reader` | P: a file name that is not utf8 opens and is named escaped |
| `a_pattern_width_or_option_that_is_not_utf8_is_refused_by_name` | P and C: the same name |
| `an_argument_in_an_error_is_never_echoed_raw` | C: the same name |
| `nothing_after_a_double_dash_is_an_option_without_a_terminal` | P: nothing after a double dash is an option |
| `a_pagers_flags_are_ignored_on_a_pipe_and_a_long_option_is_not` | C: the same name |
| `a_pipe_past_the_limit_is_cut_in_the_modes_that_print` | P: the same name |
| `a_cut_pipe_is_reported_by_every_mode_that_prints` | C: the same name |
| `a_relative_xdg_directory_is_ignored_not_resolved_against_the_folder` | P: a relative xdg folder is ignored |
| `the_double_dash_and_unknown_options_behave_the_same_at_a_terminal` | P: the double dash and unknown options are the same at a terminal |
| `a_fifo_where_config_or_state_should_be_does_not_hang_startup` | P: a fifo where the config or the state should be holds nothing up |
| `the_settings_pane_names_the_theme_that_is_showing` | P: the settings name the theme that is showing |
| `the_man_page_and_readme_name_every_config_key_and_option` | `scripts/man_page.blood` |

| `stdin.rs` (7) | Now |
|---|---|
| `piped_in_and_out_renders_plain`, `dash_is_the_same_document_explicitly` | P: a document piped in and out is printed plain |
| `a_pattern_with_dash_prints_the_match_report` | C: a pattern with a dash prints the match report |
| `plain_dash_reads_stdin_at_a_width` | C: the same name |
| `piped_linear_output_keeps_the_width_contract_a_file_gets` | C: the same name |
| `binary_on_a_pipe_is_refused_by_every_whole_read_path` | C: binary on a pipe is refused by every path that reads it whole |
| `a_pipe_and_a_file_decide_alike` | C: the same name |

| `input_edges.rs` (5) | Now |
|---|---|
| `a_stray_latin1_byte_reads_through_every_piped_mode` | C: a stray latin1 byte reads through every mode |
| `a_stray_latin1_byte_in_a_file_reads_and_a_binary_is_refused_plainly` | the same, and P: a binary file is refused plainly by every mode |
| `a_negative_width_is_refused_not_dropped` | P: a negative width is refused and not dropped |
| `line_zero_is_the_top_of_a_file_that_exists` | C: a stray latin1 byte… |
| `a_folder_with_a_pattern_is_called_a_folder` | C: the same name |

| `terminal_output.rs` (7) | Now |
|---|---|
| `the_pattern_report_strips_control_characters_from_document_lines`, `the_pattern_report_on_stdin_strips_control_characters`, `the_task_report_strips_control_characters_from_task_text` | P: a report strips the control characters of the document |
| `the_piped_home_listing_escapes_hostile_file_names`, `the_piped_home_listing_keeps_colliding_names_apart`, `did_you_mean_escapes_the_name_it_suggests` | C: the piped listing escapes hostile names and keeps them apart |
| `a_missing_hostile_name_is_escaped_in_the_error` | P: a missing file with a hostile name is escaped in every error |

What the Rust never asked, of `P`: every key and signal that ends it, from the page, the
list and a pipe; a stop and going on; Ctrl-C while a walk, a search, the tags, pictures,
diagrams, a silent pipe or an endless one is under way; a reader of its output that goes
away; and a full disk.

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

## The desktop reader

`carrel_gtk` stands on `gtk`, our own bindings to GTK 4 and WebKitGTK 6. Blood's
`ui` packages draw their own windows and have no web view. The one third-party
binding, `blood-gtk`, has no WebKit, wants Blood 0.0.26 and 150 KB of C, and
drops events past 1,024.

- `gtk/symbols.txt` names each C function used; `generate bindings` writes
  `raw.blood` from the installed GIR files. There is no C of our own.
  `generate layouts` holds every declaration to C's headers, those by hand too.
  It writes C from them and reads the types back from Clang's debug information.
  Blood itself holds a `@c_symbol` handler to its `@c_fn`, and to the C function it
  is handed to; one connected to a signal goes as a bare address, and `layouts`
  knows only those that a class structure shows. An `Obj` is any pointer: that
  a `cairo_t` goes where C wants a `PangoLayout` is seen by nobody.
- `Obj`, a C address, can be made in `gtk` only. A program holds `Id`s, which
  carry the turn of their slot: one used after its object went is a trap, never
  a read of freed memory.
- A `Scope` is a window and all in it. Ending it disconnects handlers, stops
  timers, calls off dialogs and drops the references. Dialogs come first and
  are waited for: GTK destroys one twice if its window goes before its answer.
- No code of the program runs inside a C callback, but for its side of the page. Callbacks put an `Event` in a
  queue and `Ui.next` hands them over. What must be answered at once is data the
  callback reads: the `Gate` of a web view, `KeyRule`s, layouts (`Plan`) and
  drawings (`Stroke`, `Layer`).
- The Rust reader's page script is a library here, `blood/page`, which WebKit
  loads into the page's process: a web process extension, a `cdylib` with an
  `@export`. WebKitGTK 6 has no DOM functions in C, only JavaScriptCore's, so it
  works by getting, setting and calling properties (`gtk/src/page.blood`). The two
  sides send each other a name and a list of `u32`.
  - Its work is done inside C callbacks, as it has no loop of its own. Blood stops
    a trap at the edge of a `@c_fn`, which then returns 0, but a `std.hot` box that
    was lent at that moment stays lent, and every later callback finds nothing in
    it. So the state is copied out, and changed in closures that call nothing.
  - A call costs about a microsecond and a range of text some four, where a script
    has them for a tenth of that. What goes over all text nodes is therefore one
    call that is given the page's own functions (`index` in `side.blood`).
  - WebKit loads every `.so` in the folder it is told, and says nothing if there is
    none. The folder is named for the version, and holds that one file.
- `gtk.decide` is the whole navigation policy, and it is pure. It allows the one
  load the program just asked for, once, and refuses the rest.
- Only `gtk.wake` may be called off the first thread. The compiler does not hold
  a worker to that: `Ui` is not `shareable`, but a worker given `gtk.Toolkit`
  could call the raw functions that take no `Obj`.
- `main.blood` owns the `App` and every `Reader`, takes the events and lends both
  down: `window.blood` puts a window together, `reader.blood` is a document in
  it, `home.blood` the home page, the drawer and the folder. `desk`, `tree` and
  `stage` own their widgets and know nothing of the reader: `hear` gives back
  what was asked of them.
- A folder is walked, and everything read or written, on a worker (`jobs.blood`).
  An answer carries the number of its request, and only the last one counts.
  What cards say of files (`Known`) goes out with a walk and comes back with it.
- What is made again while a window lives has a `Scope` of its own: a section of
  the home page, the list of other folders, the window of keys. They are ended
  before the window is destroyed.
- The page is the same byte for byte as the Rust's, over 2,768 documents. The
  reading position, the places and the settings are the same files, and each
  reader goes back to the pixel the other left.
- The fonts, their licenses and the icons are inside the binary, as base64 in
  `fonts.blood` and `data.blood`, which `generate data` writes from the
  Rust's files. They are unpacked to `desktop-1` in the cache folder, as the Rust
  does; the licenses are unpacked only here.
- Fixed here and left in the Rust, besides the four under "Shared state":
  - A file dropped over the page is lost there, because the web view takes the
    drop. Here the window hears it first.
  - "There is no Markdown in this folder yet" stays up there after the first
    document appears.

Two sets of tests in `program_tests` try it from outside. `desktop_tests.blood`
starts Xvfb and a D-Bus daemon for each test, with a new environment and a folder of
its own, and `x_tests.blood` speaks the X protocol to that display: no library, so the
package links none.

- `--tag window` (`window_tests`, `window_home_tests`): the reader that
  `CARREL_GTK_PROGRAM` names, by keys, clicks and drops. Name it where it was built, for
  a lone copy lacks its library. Each ends by closing it, and fails on any complaint of
  GTK's and on anything kept.
- `--tag built` (`built_tests`): the bindings, by `gtk/tools/probe/program`: what a page
  can reach, what is left of windows made and thrown away, a stale handle. The tests
  build it themselves.
- Never start `Xvfb -displayfd` without a number. It takes the socket of display 0 from an
  Xwayland that is in use, and programs started on that desktop find the wrong display.
- The bus knows no services. With the usual session's bus a portal, a settings daemon and
  an accessibility bus start on it, and outlive the test.
- Wait for a change with `changes`, which wants the look from before, and for a way back
  with `returns`. A look taken while something still moves makes either wrong: take it
  with `still`. Places are pixels of the first window, and a new font or margin moves them.
- To see whether something moves, look at both ends of it in one `look`. The time since a
  key says nothing on a busy machine.
- A child started by `launch` gets SIGTERM from the kernel when the test's thread goes. A
  test that traps or is killed runs no `defer`.
- A build with `--asan` runs under the window tests with
  `ASAN_OPTIONS=detect_leaks=0`. With leaks on, what is told is what fontconfig,
  Pango, Mesa and JavaScriptCore keep for the life of the program.
- With a 1 MB document the reader itself takes 107 to 140 MB, the Rust 109 to 142;
  tables and lists take 8 to 12 more than there, a page of a few lines the
  same. That is the allocator's: a document is made on a worker, and
  `trim_heap` leaves the free end of a worker's arena alone. With
  `MALLOC_ARENA_MAX=1` it is 6 to 9 less than the Rust. Setting that from here
  would change every allocation of GTK's too, so it is not done.
- Text that goes away can leave a row of specks under GTK 4.24: what it redraws
  is a pixel short. It is gone with the next redraw.

## Diagrams (`diagrams/`)

- Blood's `mermaid` package was tried first. It reads 485 of the
  1,052 sample diagrams that Rust draws, and none of ten of the kinds, and it
  lays out in pixels. So the parts of merman-core and merman-ascii that draw text
  are ported, with parsers written by hand. Colors are dropped: Rust asks
  merman for plain text.
- These Gantt charts hang the Rust renderer or hold it for seconds,
  and do not here: a `dateFormat` of dozens of `D` and `M`, one of thousands of
  nested fields, and a task that spans thousands of years with days off. Past
  5 million days a task with days off is refused as too large.
- Subgraphs or states that hold each other's nodes can keep Rust
  busy for minutes, which only its time budget ends. Here three limits do
  (`MAX_CLEARING_WORK`, `MAX_ROUTING_GRID`, `MAX_ROUTING_WORK`), set past what
  Rust draws in its 5 seconds, so nothing the reader shows is lost.
- The front matter of a diagram is read by a small YAML parser.
  Anchors, aliases, tags, `|` and `>` text inside `[..]` or `{..}`, and tabs in
  the indentation are refused, so such a diagram stays source. Nor are
  `dompurifyConfig` overrides read, and a color in `themeVariables` that Rust
  cannot read refuses the diagram there and not here.
- A state that is named before the group of that name opens, or a
  group inside itself, is drawn by Rust in an order that changes from one run
  to the next. Here it is always one of those. A least value of `-0` in an
  `xychart` may be shown as `0` or `-0`.
- Some of merman's flaws are kept, since the art is to be the same.
  `#35;` in a class or an entity shows as `ﬂ°°35¶ß`, and an `accDescr {` that
  never closes drops the rest of an `xychart` unsaid.

## Ledger

| Rust | Blood | State |
|---|---|---|
| `core/position.rs` | `core/src/position.blood` | done |
| `core/hidden.rs` | `core/src/hidden.blood` | done, all tests |
| `core/layout/pack.rs` | `core/src/layout_pack.blood` | done, all tests |
| `pulldown-cmark` 0.13.6 | `cmark/` | done, for the options Carrel uses; not the HTML writer, heading attributes, old footnotes or the broken-link callback (nor their tests) |
| `unicode-linebreak` 0.1.5, `unicode-segmentation` 1.13.3 (clusters), `unicode-width` 0.2.2 | `core/src/{linebreak,grapheme,width}.blood` | done; tables from `generate unicode` |
| `core/layout/units.rs` | `core/src/layout_units.blood` | done, all tests; dividing a word is the caller's closures |
| `core/layout/mod.rs` | `core/src/layout_{width,wrap,blocks}.blood` | done, all tests |
| `document.rs`: `meta_split` | `core/src/meta.blood` | done, its test too |
| `core/hyphen` | `hyphen/`, `core/src/document_language.blood` | done, all tests |
| `core/diff.rs`, `highlight/diff_words.rs` | `core/src/diff*.blood` | done, all tests |
| `core/math.rs`, `pulldown-latex` | `latex/src/*.blood` | done, all tests |
| `core/document.rs` | `core/src/document*.blood`, `text.blood` | done, all tests |
| `core/search.rs`, `regex` | `core/src/search.blood`, package `regex` | done, all tests |
| `core/source_filter.rs` | `core/src/source_filter.blood` | done, all tests |
| `core/html.rs` | `core/src/html.blood` | done, all tests; `page` borrows the program's `Highlighter` |
| `core/highlight.rs` | `core/src/highlight.blood` | done, all tests |
| `syntect` 5.3.0 (parsing), `fancy-regex` 0.16.2 | `grammars/` | done for the 75 bundled languages; see "The grammar engine" |
| `carrel-state`: intent, text, fuzzy, clip, config | `state/` | done, all tests |
| `carrel-state`: state, marginalia, wiki, scan, links | `state/` | done, all tests, `tests/kept_copies.rs` too |
| `carrel-state`: grep, tags | `state/src/{grep,tags,tag_page,crew,job}.blood` | done, all tests; that dropping a search cancels it is tested as `leave` |
| `ratatui` 0.30.2, `crossterm` 0.29.0 | `term/` | what carrel uses is done; see "The terminal layer" |
| `carrel/math_art.rs` | `carrel/src/math_art.blood` | done, all tests |
| `carrel/theme.rs` | `carrel/src/{theme,palettes}.blood` | done, all tests; palettes from `generate palettes` |
| `carrel/omarchy.rs` | `carrel/src/omarchy.blood` | done; `start.blood` finds and reads the file |
| `carrel/layout.rs` | `carrel/src/layout{,_tables,_ui}.blood` | done, all tests |
| `carrel/view.rs`, `action.rs` | `carrel/src/{view,action}.blood` | done, all tests |
| `carrel/keymap.rs`, `keys.rs` | `carrel/src/{keymap,keys}.blood` | done, all their own tests |
| `carrel/home.rs`, `app.rs` | `carrel/src/{home,app}*.blood` | done, all 270 tests |
| `carrel/{annotation_state,breadcrumb,footer,menu,peek,status}.rs` | the same names | done, all tests |
| `carrel/main.rs`: `key_action`, `pane_key` | `carrel/src/dispatch.blood` | done, with the 28 tests of `main.rs` that press through it |
| `carrel/plain.rs`, `ansi.rs`, `cli.rs`, `stream.rs` | `carrel/src/{plain,ansi,cli,stream}.blood` | done, all tests |
| `carrel/main.rs`: arguments, and all that prints and exits | `carrel/src/command.blood`, `program/` | done; `tests/stdin.rs`, `input_edges.rs`, `terminal_output.rs`, `linear_width.rs`, `conformance.rs`, `cell_widths.rs` and `command_line.rs` and `pty.rs` are ported; see "The finished program, from outside" |
| `carrel/main.rs`: the loops, the pointer, the reloader | `carrel/src/{main_loop,pointer,clocks,resize,errand,scanning,searches,nearby,glance,art,pipe,start}.blood` | done, all tests but one; see "The loop" |
| `carrel/images.rs`, `Images` in `main.rs` | `images/src/{plan,pictures}.blood`, `carrel/src/images.blood` | done, and `Images` is `art.blood`; `sync_key`, `plan` and `plan_consented` are in `carrel` |
| `image` 0.25.10 (PNG, JPEG, GIF, WebP), `ratatui-image` 11.0.6 | `images/` | done; see "Pictures in the terminal" |
| `carrel/render.rs`, `annotation_render.rs` | `carrel/src/render*.blood` | done, all tests, and those of `tests/` that look at a frame; see "Drawing" |
| Mermaid (`merman`, `merman-core`, `merman-ascii` 0.8.0-alpha.5) | `diagrams/src/*.blood` | done, all 14 kinds of diagram; see `diagrams/tools/oracle/run.sh` |
| `carrel/diagrams.rs` | `diagrams/src/{art,limits}.blood`, `carrel/src/diagrams.blood` | done; the worker is `art.blood` |
| `carrel-gtk` | `gtk/`, `carrel_gtk/`, `page/` | done, all tests, and looked at beside the Rust; see "The desktop reader" |
| packaging, CI | `release/` | waits for the switch; see "Releases and the switch" |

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

## Releases and the switch

Everything done to Carrel that is not writing it is a program in Blood, in
`scripts/` at the root of the repository: `blood run -- TASK`, and alone it lists
the tasks. The Python and shell it was written after is in this branch's history.

- **It is a package of its own, not one of this workspace.** Blood opens no
  workspace while a package of its lock file is not in the cache, not even to
  run a member that uses none, and unpacking `CARREL_PACKAGES` into the cache is
  one of the tasks. So the root is a workspace too, with two members: itself and
  `blood/generate`, which is in both and uses no package. Neither may ever use one.
- `blood run` keeps the folder it is started in and passes the exit code on. A
  started `blood` finds its own workspace by the folder it is given.
- It compiles itself for the machine, so a recipe sets `BLOOD_CPU=generic` before
  it, and every machine that runs a task needs Clang.
- `scripts.generated` calls `generate` as functions. As a command, in `blood/`, it
  would want the packages.
- `std.regex` is a package, so the checks read by hand: `scripts.code` finds names
  in Blood source, and `scripts.text` parts of lines.

| | Replaces |
|---|---|
| `build`, `test`, `install` | cargo; `test` is check, test, the program from outside, and lint. Blood has no formatter |
| `scripts/install-toolchain.sh`, `toolchain.sha256` | rustup: Blood, by version and SHA-256. A script, as there is no Blood before it |
| `fetch-packages` | `cargo vendor`: Blood's packages in one archive, for builds without a network |
| `stamp-version`, `VERSION` | editing `Cargo.toml` and each recipe |
| `stamp-release`, `check-discipline`, `check-packaging`, `build-deb` | the scripts of those names; `build-deb` runs `dpkg-deb`, not cargo-deb |
| `break-checks` | breaks each rule of the two checks in a copy |
| `notices` | the hand-written `THIRD-PARTY-NOTICES`, now made from the `NOTICES` and licenses here |
| `dist.toml`, `dist-workspace.toml` | `[package.metadata.dist]`; dist still makes the archives, installer and formula |

Deleted with the Rust: `crates/`, `frontends/`, `Cargo.toml`, `Cargo.lock`, and the
old `scripts/`. The oracles went last. What `blood/` needs
was copied: `carrel/text/`, `carrel/palettes.toml`, `carrel_gtk/assets/`,
`hyphen/patterns/`, `notices/`.
**`check-copies.sh` compares the copies with the Rust. Run it whenever the Rust
changes**, and copy again what it names.

### The switch

Steps 1 to 5 were done on 2026-12-29, on the branch `blood-port`. It and the tag
`rust-final` were pushed, and the branch was merged as PR #2 on 2027-01-01 and deleted. `switch-over.sh` and `check-copies.sh` are
in that tag.

1. The tables in "The finished program, from outside" say where each test of
   `crates/carrel/tests` went. They have done their work once those files are gone.
2. `release/scripts/check-copies.sh`, `test.sh --desktop`, `check-discipline.sh`,
   `check-packaging.sh`, `break-checks.py`, and the oracles a last time.
3. Tag the last commit with the Rust `rust-final` and push the tag. `main` is
   ahead of `v2026.12.26`, so that tag will not do. `release.yml` ignores it, since
   it holds no version.
4. In a clean checkout, `blood/release/scripts/switch-over.sh`. It checks the
   copies, deletes the Rust, applies the patches, moves the files into place and
   lists what still speaks of the Rust. It stages and does not commit. If a patch no
   longer applies, the document moved on: make the change by hand.
5. Bring `docs/STATUS.md` and `CHANGELOG.md` up to date. The patches have done it for
   the other documents, but for what changed in the code since they were made.
6. Run the gates again, commit, push a branch and let CI run. Done on
   2027-01-01, in draft PR #2, with all six builds. A pull request runs `release.yml`
   through its plan only; `pr-run-mode = "upload"` in `dist-workspace.toml` makes it
   build too, and was taken out again. The builds found two defects, both fixed: a call
   only Linux has was reachable on a Mac, and git refused the checkout in a container.
7. Try the Mac and ARM programs on such machines. Then release as
   `docs/DEVELOPMENT.md` says.

### The oracles, afterwards

They build the Rust, so they are where it is: in the tag `rust-final`, with every
generator that reads the source of a Rust crate. A tool that this file or a comment
names and that is not here is there, at the same path. To run one on today's Blood:

```bash
git worktree add /scratch/both rust-final
git archive HEAD blood | tar -x -C /scratch/both
sh /scratch/both/blood/core/tools/layout-oracle/run.sh /scratch/work
```

Run `cargo fetch` in that folder first: they build without a network. A source file
deleted since the tag has to be deleted there too.

The golden tests and the tables they wrote are here and are kept by hand now. When a
change is meant to alter what a golden test holds, look at the new answer, then put it
in the test.

### What has been tried

On 2026-12-29, on one x86-64 machine, from a rehearsed switch, but for the row of GitHub's. "Ran" is `--version`
and `--plain README.md`, the same bytes for
the same README. The full screen was not
ported in the tree they were made from, so none has opened a document in one.

| | Built | Installed and ran |
|---|---|---|
| x86_64 GNU archive | AlmaLinux 8, glibc 2.28, by the steps of `release.yml` | AlmaLinux 8, Ubuntu 22.04 |
| x86_64 musl archive | Ubuntu 24.04, by the same steps | Alpine 3.22, Debian 12 |
| aarch64 musl | Debian 13, from x86_64 | under qemu only |
| all six targets, and the installer, formula and source archives | GitHub, by `release.yml`, 2027-01-01 | each on its own system, there; the Intel Mac's under Rosetta |
| shell installer | by dist | over the last Rust release: Ubuntu 22.04, AlmaLinux 8, Alpine 3.22 |
| `PKGBUILD-carrel`, `-bin` | Arch, no network, checks run | Arch |
| `carrel.spec`, with the desktop | Fedora 43, no network, tests run | Fedora 43 |
| `.deb` (amd64) | Ubuntu 24.04 | Debian 12, Ubuntu 22.04 |
| `carrel-package.nix` | nixos-unstable, sandboxed, tests run | there |
| Homebrew formula | by dist | its Ubuntu image, x86_64 |
| the gate and desktop jobs | their steps, in Ubuntu 24.04 (GTK 4.14) | |

The desktop reader's window test passes with GTK 4.14 and with this machine's.

`switch-over.sh` itself, not the rehearsal, ran in a clone with `blood-port-draw` and
`blood-port-loop` merged in (the only conflict was in this file). Both checks and 2,260
tests passed afterwards, and the program opened `README.md` on a pseudo-terminal and
closed it.

Released as 2027.1.1 on 2027-01-01. Every job that publishes passed. Checked from the public
addresses: the checksums, the installer, the formula in the tap, and the version COPR offers
on Fedora 43 and 44. Not tried: `brew install`, `dnf install`, and installing the `.deb`.
