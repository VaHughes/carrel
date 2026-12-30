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
- Loops have no labels. A `for` over data to leave two deep wants a function.
- Top-level names, `priv` ones too, are one set for a whole namespace.
- `if try f(x) is .Ok(y)` does not bind `y`; write `(try f(x)).ok() is .Some(y)`,
  or name the result first.
- A function type cannot name failures: hand down `() -> std.Result<T, E>`.
- A closure in a `let` or a field may capture nothing. Pass it as an argument.
- An array literal in a `let` stays an array. For a `Vec` parameter, say
  `let xs: Vec<T> = [..]`.
- `out[a..b]` bound to a name cannot be written to; pass `mut out[a..b]` on.
- `std.bytes.store_*` want a `buf`; for a `Vec` or slice there is `store_*_slice`.
- `Vec.pop` fails with `std.NotFound`; it gives no `Option`.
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
- `.saturating_sub` is on `u32` and `u64`, not on `u16`.
- A match guard on a payload that is not `Copy` is an unsupported construct:
  write `if x is .Some(v) && cond(v)`.
- Overwriting a linear field is refused: `std.mem.replace`, then end the old one.
- A layer is provided in a test or in `main` only. A helper says `needs`.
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
- A `std.sync.Channel` closes for good when its last `Sink` goes, and a later
  `send` or `try_recv` says so only in its result. Whoever owns a channel whose
  senders come and go keeps a sink too (`carrel_gtk.Crew`).
- `@derive(Clone)` is refused: whatever is not `linear` has `.clone()` already.
- `try` stands before a call or a block, not before a chain: `(try f()).ok()`.
- A pattern lends what it binds, and it cannot be `mut`. To change what an
  `Option` holds, take it out with `std.mem.replace`, change it, put it back.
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
- `RealDisk` brings a clock and more, so `provide` it beside single layers
  (`SystemFs`, `SystemStdio`), not beside `Host`.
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
- `.clone()` of a `view str` is a view still; `.to_owned()` owns its bytes.
- An `Option`'s payload cannot be changed in place: `std.Option.take(mut x)`,
  change it, and put it back.
- A function type forwards `fails E`. It cannot name a failure or `needs`.
- A tuple is no default for a field: call a function that returns it.
- `if (try f()) is .Ok(x)` needs its parentheses, and there is no `if let`.
- A closure whose parameter the callee moves is written `{ move x => .. }`.
- `priv fn T.method` is seen in its file only; a bare `fn` in its namespace.
- `x ?? y` on a field borrows it: clone first.
- std cannot change the working folder of the program itself, only of one that
  it starts.
- `provide` refuses a layer that a bundle beside it brings already.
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
- A test has 30 seconds. On a loaded machine a property needs more:
  `BLOOD_TEST_TIMEOUT_MS`.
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
- A pattern has no `mut`. To change one field of what an `Option` holds, take it
  out and put back `.Some(T { field: v, ..move m })`.
- An element of a loop cannot be lent in two parts, `f.app.on_resize(mut f.words)`:
  `aliased_call_arguments`. Give it a method.
- A `[..]` literal has `for` and no `.contains`, `.iter` or `.extend`.
- `u16` has no `saturating_sub`: `carrel.layout.less16` and `plus16`.
- A comprehension has one `for`.
- `if`-chains that end in `.None` need `let x: Option<T> = ..`.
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
  what a key means. Both loops call that one dispatcher.
- What each kind of loop work reads and sets in `App`. After setting anything
  that has a height, call `App.relayout`.

  | Work | When | Sets |
  |---|---|---|
  | start | once | `library_root` (`direct_open_root`), `config_dir`, `state_dir`, `cache_dir`, `launch_dir`, `cwd`, `user_home`, `font_px`, `image_kind`, `theme_name`, and the settings from the config |
  | outboxes | after each action | takes `clipboard`, `theme_cycle`, `goto_home` |
  | scan | `home.scanning`; when `home.root` moves; every 2 s | `Home.push_many`, `finish_scan`, `begin_rescan`, `abort_scan` |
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
  `tools/gen_pages.py`, and `--check` says whether it is current;
  `src/quoted_table.blood` comes from `tools/gen_quoted.rs`.
- `tools/app-oracle/run.sh WORK` compares layouts, keys, printed text and the two
  programs with the Rust, and plays scripts of keys and clicks to both `App`s.
  `compare_app.py WORK FILE.arc N` cuts script N down to what still differs.
- `against.sh WORK` runs the Rust's own tests of its program (`stdin.rs`,
  `command_line.rs`, `input_edges.rs`, `terminal_output.rs`, `pty.rs`) on the
  Blood one: all 83 pass.
- On 1 MB of mixed Markdown (`appdump time FILE`, `blood-dump time FILE`) a
  resize takes 8 ms to the Rust's 6, a fold 9 to 7, a reload 30 to 30, a letter
  of a search 0.3 to 0.4, and a move under a microsecond on both.
- A golden script is one that says the same from two folders with different
  names, since the picker looks for letters in the whole path.

- `carrel.omarchy.read` takes the file's bytes. The caller finds the file and
  reads it with `carrel_state`'s `read_regular`.
- `release/scripts/check-discipline.sh` holds the list of pure files to the rule, and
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
  allow-passthrough on`, which ratatui-image runs by itself; here the program
  has to run it, once, and only if `picker().tmux`.
- `sync_key`, `plan` and `plan_consented` belong to `App` and are to be written
  there, on `local_requests` and `judge`. A key like the last means nothing to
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

### Tests that run elsewhere

No test waits. `pty.rs` (all 51) and 7 of the 13 tests of `command_line.rs` want a
terminal, a limit on memory or the man page, and are not written in Blood:
`against.sh` runs them, as they are in the Rust, on the Blood program.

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
  `fonts.blood` and `data.blood`, which `tools/gen_data.py` writes from the
  Rust's files. They are unpacked to `desktop-1` in the cache folder, as the Rust
  does; the licenses are unpacked only here.
- Fixed here and left in the Rust (see "Shared state" for the four before):
  - A file dropped over the page is lost there, because the web view takes the
    drop. Here the window hears it first.
  - "There is no Markdown in this folder yet" stays up there after the first
    document appears.

`gtk/tools/probe/probe.py FOLDER [ROUNDS]` tries the bindings: what a page can
reach, what is left of windows made and thrown away, a stale handle.
`carrel_gtk/tools/window.py BINARY FOLDER [SHOTS]` tries the reader by keys,
clicks and drops, and fails on any complaint of GTK's and on anything kept at the
end. `carrel_gtk/tools/beside.py` drives the Rust reader and this one alike and
counts the pixels that differ: run it after a change to anything seen.
`gtk/tools/headless.py` keeps all three off the real desktop.

- A build with `--asan` runs under `window.py` with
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
| `core/source_filter.rs` | `core/src/source_filter.blood` | done, all tests |
| `core/html.rs` | `core/src/html.blood` | done, all tests; `page` borrows the program's `Highlighter` |
| `core/highlight.rs` | `core/src/highlight.blood` | done, all tests |
| `syntect` 5.3.0 (parsing), `fancy-regex` 0.16.2 | `grammars/` | done for the 75 bundled languages; see "The grammar engine" |
| `carrel-state`: intent, text, fuzzy, clip, config | `state/` | done, all tests |
| `carrel-state`: state, marginalia, wiki, scan, links | `state/` | done, all tests, `tests/kept_copies.rs` too |
| `carrel-state`: grep, tags | `state/src/{grep,tags,tag_page,crew,job}.blood` | done, all tests; that dropping a search cancels it is tested as `leave` |
| `ratatui` 0.30.2, `crossterm` 0.29.0 | `term/` | what carrel uses is done; see "The terminal layer" |
| `carrel/math_art.rs` | `carrel/src/math_art.blood` | done, all tests |
| `carrel/theme.rs` | `carrel/src/{theme,palettes}.blood` | done, all tests; palettes from `carrel/tools/gen_palettes.py` |
| `carrel/omarchy.rs` | `carrel/src/omarchy.blood` | done; `start.blood` finds and reads the file |
| `carrel/layout.rs` | `carrel/src/layout{,_tables,_ui}.blood` | done, all tests |
| `carrel/view.rs`, `action.rs` | `carrel/src/{view,action}.blood` | done, all tests |
| `carrel/keymap.rs`, `keys.rs` | `carrel/src/{keymap,keys}.blood` | done, all their own tests |
| `carrel/home.rs`, `app.rs` | `carrel/src/{home,app}*.blood` | done, all 270 tests |
| `carrel/{annotation_state,breadcrumb,footer,menu,peek,status}.rs` | the same names | done, all tests |
| `carrel/main.rs`: `key_action`, `pane_key` | `carrel/src/dispatch.blood` | done, with the 28 tests of `main.rs` that press through it |
| `carrel/plain.rs`, `ansi.rs`, `cli.rs`, `stream.rs` | `carrel/src/{plain,ansi,cli,stream}.blood` | done, all tests |
| `carrel/main.rs`: arguments, and all that prints and exits | `carrel/src/command.blood`, `program/` | done; `tests/stdin.rs`, `input_edges.rs`, `terminal_output.rs`, `linear_width.rs`, `conformance.rs`, `cell_widths.rs` and the half of `command_line.rs` without a terminal are ported, the rest runs by `against.sh` |
| `carrel/main.rs`: the loops, the pointer, the reloader | `carrel/src/{main_loop,pointer,clocks,resize,errand,scanning,searches,nearby,glance,art,pipe,start}.blood` | done, all tests but one; see "The loop" |
| `carrel/images.rs`, `Images` in `main.rs` | `images/src/{plan,pictures}.blood`, `carrel/src/images.blood` | done, and `Images` is `art.blood`; `sync_key`, `plan` and `plan_consented` are in `carrel` |
| `image` 0.25.10 (PNG, JPEG, GIF, WebP), `ratatui-image` 11.0.6 | `images/` | done; see "Pictures in the terminal" |
| `carrel/render.rs`, `annotation_render.rs` | `carrel/src/render*.blood` | done, all tests, and those of `tests/` that look at a frame; see "Drawing" |
| Mermaid (`merman`, `merman-core`, `merman-ascii` 0.8.0-alpha.5) | `diagrams/src/*.blood` | done, all 14 kinds of diagram; see `diagrams/tools/oracle/run.sh` |
| `carrel/diagrams.rs` | `diagrams/src/{art,limits}.blood`, `carrel/src/diagrams.blood` | done; the worker is `art.blood` |
| `carrel-gtk` | `gtk/`, `carrel_gtk/` | done, all tests, and looked at beside the Rust; see "The desktop reader" |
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

`blood/release/` is what Carrel needs once the Rust is gone, at the paths it will
have in the repository. Until then the Rust ships from the files that are there
now, and nothing outside `blood/` has changed. The scripts run where they stand
(`release/scripts/test.sh`): `lib.sh` finds the root, and `at PATH` prefers the
file in `blood/release`.

| In `blood/release/` | Replaces | |
|---|---|---|
| `scripts/build.sh` | `scripts/build.sh`, and what cargo did | both programs; `--dist` as dist calls it |
| `scripts/test.sh` | `cargo test`, `clippy`, `fmt` | check, test, lint. Blood has no formatter |
| `scripts/install.sh` | | the installed layout, for every source recipe |
| `scripts/install-toolchain.sh`, `../toolchain.sha256` | rustup | Blood, by version and SHA-256 |
| `scripts/fetch-packages.sh` | `cargo vendor` | Blood's packages in one archive, for builds without a network |
| `scripts/stamp-version.sh`, `../VERSION` | editing `Cargo.toml` and each recipe | |
| `scripts/stamp-release.sh`, `check-discipline.sh`, `check-packaging.sh`, `build-deb.sh` | the files of those names | `build-deb.sh` runs `dpkg-deb`, not cargo-deb |
| `scripts/break-checks.py` | | breaks each rule of the two checks in a copy |
| `scripts/notices.py`, `THIRD-PARTY-NOTICES` | the hand-written `THIRD-PARTY-NOTICES` | made from the `NOTICES` and licenses in `blood/` |
| `dist.toml`, `dist-workspace.toml` | `dist-workspace.toml`, `[package.metadata.dist]` | dist still makes the archives, installer and formula |
| `.github/workflows/` | the four of the same names | and `gate.yml`, which `ci.yml` and `release.yml` call |
| `contrib/packaging/` | the five recipes | |
| `contrib/*.desktop`, `carrel.png`, `carrel-gtk.1` | `contrib/carrel.desktop` | the desktop reader had none installed |
| `patches/` | | README, CONTRIBUTING, AGENTS, the documents, `carrel.1`, `.gitignore` |

Deleted with the Rust: `crates/`, `frontends/`, `Cargo.toml`, `Cargo.lock`, and the
old `scripts/`. Nothing in `blood/` reads those now but the oracles. What it needs
was copied: `carrel/text/`, `carrel/tools/palettes.toml`, `carrel_gtk/assets/`,
`hyphen/patterns/`, `latex/tools/argument_lists.rs`, `notices/`.
**`check-copies.sh` compares the copies with the Rust. Run it whenever the Rust
changes**, and copy again what it names.

### The switch

1. The terminal reader is whole. `against.sh` compiles the Rust's `pty.rs` and
   `command_line.rs` from `crates/carrel/tests`, so decide where those live once
   the Rust is gone. The guards among them that hold the man page to the help
   sheets, gestures included, and to the settings are `release/scripts/man-page.py`.
2. `release/scripts/check-copies.sh`, `test.sh --desktop`, `check-discipline.sh`,
   `check-packaging.sh`, `break-checks.py`, and the oracles a last time.
3. Tag the last commit with the Rust `rust-final` and push the tag. `main` is
   ahead of `v2026.12.26`, so that tag will not do. `release.yml` ignores it, since
   it holds no version.
4. In a clean checkout, `blood/release/scripts/switch-over.sh`. It checks the
   copies, deletes the Rust, applies the patches, moves the files into place and
   lists what still speaks of the Rust. It stages and does not commit. If a patch no
   longer applies, the document moved on: make the change by hand.
5. Go through `docs/ARCHITECTURE.md`: what it says of drawing and of the event loop
   describes the Rust. Bring `docs/STATUS.md` and `CHANGELOG.md` up to date.
6. Run the gates again, commit, push a branch and let CI run. Its workflows have
   never run on GitHub. A pull request runs `release.yml` through its plan only,
   so try all six builds before the first tag, with `pr-run-mode = "upload"` in
   `dist-workspace.toml` on that branch.
7. Try the Mac and ARM programs on such machines. Then release as
   `docs/DEVELOPMENT.md` says.

`switch-over.sh --rehearsal` does step 4 in a scratch clone at any time.

### The oracles, afterwards

They build the Rust from `crates/`, beside `blood/`. Give them a folder with both:

```bash
git worktree add /scratch/both rust-final
rm -rf /scratch/both/blood && cp -R blood /scratch/both/
sh /scratch/both/blood/core/tools/layout-oracle/run.sh /scratch/work
```

Run `cargo fetch` in that folder first: they build without a network. Tried so on
2026-12-29: the layout oracle, 2,200,440 rows and none different, and the document oracle,
stopped after nine minutes with nothing different. The others were not run that way.
`beside.py` wants the Rust desktop reader built the same way.

### What has been tried

On 2026-12-29, on one x86-64 machine, from a rehearsed switch. "Ran" is `--version`
and `--plain README.md`, the same bytes for
the same README. The full screen was not
ported in the tree they were made from, so none has opened a document in one.

| | Built | Installed and ran |
|---|---|---|
| x86_64 GNU archive | AlmaLinux 8, glibc 2.28, by the steps of `release.yml` | AlmaLinux 8, Ubuntu 22.04 |
| x86_64 musl archive | Ubuntu 24.04, by the same steps | Alpine 3.22, Debian 12 |
| aarch64 musl | Debian 13, from x86_64 | under qemu only |
| the other three targets | no finished archive | no |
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

Not tried, and not claimed to work: anything on macOS; the ARM builds on an ARM
machine; every workflow on GitHub; the download links of a release, as there is none.
