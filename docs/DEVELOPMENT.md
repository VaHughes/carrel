# Development

## Toolchain

Rust via rustup, edition 2024, workspace resolver 3. CI pins **1.97** for the gates and checks
the declared MSRV **1.95** (`rust-version` in `Cargo.toml`, set by `merman`'s floor) with
`cargo check --workspace --all-targets --locked`. Keep the two toolchain pins in `ci.yml` and
`release.yml` equal; bump them deliberately with the local toolchain (clippy runs with
`-D warnings`, so a moving `stable` would break CI on days nobody changed anything).
Run the local clippy gate on the pinned toolchain too — `cargo +1.97 clippy --workspace
--all-targets` — when the default toolchain is newer: lints differ in both directions. On
2026-11-14 a default of 1.98 passed three pushes that 1.97's `duration_suboptimal_units`
failed in CI.

rustup was installed with `--no-modify-path` on the maintainer's machine, so `cargo` may not be
on `PATH` in a fresh shell: `. "$HOME/.cargo/env"`.

## Commands

```bash
cargo test --workspace                                  # terminal and shared-crate tests
cargo clippy --workspace --all-targets -- -D warnings   # zero warnings is the bar
cargo fmt --all --check
cargo check --workspace --all-targets                   # benches still compile
./scripts/check-discipline.sh                           # the architectural guard
./scripts/check-packaging.sh                            # recipes vs what ships, .SRCINFO vs
                                                        # PKGBUILD, README links as crates.io
                                                        # rewrites them, every recipe's version
                                                        # vs Cargo.toml; pass an archive path to
                                                        # check a REAL release artifact
cargo bench -p carrel-core --bench wrap                  # reflow throughput
cargo bench -p carrel --bench resize                     # resize, reload and Back/Forward latency
cargo run -p carrel -- <FILE> [PATTERN]
cargo run -p carrel                                     # the home screen
vhs contrib/screenshot.tape                             # re-render assets/screenshot.png
vhs contrib/demo.tape                                   # re-render assets/demo.gif (needs vhs + ttyd)
```

The first five (test, clippy, fmt, discipline, packaging) plus `cargo check` are exactly what
`.github/workflows/ci.yml` runs on `main` and on pull requests; `release.yml` runs the same
gate job against the tagged commit before building anything. CI also runs
`python3 scripts/check-build-helper.py` to verify the local build helper without deleting
or building anything in the real workspace. It also builds public API documentation with
`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`; links to private
helpers are plain code, while links to public items must resolve.

When scripting the gates, run each as its own `;`-terminated command with an echoed marker and
gate on exit codes: `set -e` does not abort on the left side of `&&`, and `grep -c` exits 1 on a
zero count, which is the *clean* clippy case. After any multi-part scripted edit, grep the
written file for each piece — a mid-script abort has silently dropped tests and a paint arm
before.

The desktop reader has a separate Cargo manifest. Its CI job builds and tests it
with GTK4 and WebKitGTK installed. Local build instructions are in the
[desktop README](../frontends/carrel-gtk/README.md).

Checking the desktop reader's motion settings by hand: GTK takes them from the session's
settings portal, so a scratch `XDG_CONFIG_HOME` alone changes nothing. Run it under
`dbus-run-session` with `GSETTINGS_BACKEND=keyfile`. GTK's newer reduced-motion setting has
an ignored test that needs a display:
`cargo test --manifest-path frontends/carrel-gtk/Cargo.toml -- --ignored less_motion`.

## Running your own build

Symlink, never copy — a copied binary goes stale on the next rebuild while still answering to
`carrel`:

```bash
./scripts/build.sh
ln -sfn "$PWD/target/debug/carrel" ~/.local/bin/carrel
```

`cargo clean` breaks the link until the next successful build; so does automatic cleanup if
the following build fails. The debug build is larger and noticeably slower on a large library;
point the link at `target/release/carrel` when judging performance. The maintainer field-tests
continuously, so rebuild after every user-facing change.

### Build cache size

Use `./scripts/build.sh` (or `./scripts/build.sh --release`) for routine local builds. It
runs `cargo clean` before building if this checkout's `target/` exceeds 4 GiB, removing old
debug, test, benchmark, package, and release output together. Override the threshold with
`CARREL_BUILD_CACHE_MIB`, e.g. `CARREL_BUILD_CACHE_MIB=2048 ./scripts/build.sh`. This is a
threshold checked before building, not a hard size limit; the next helper invocation cleans
an oversized cache. Cleanup removes both debug and release executables until rebuilt.

The helper pins both final and intermediate build output to this checkout's `target/`,
ignoring `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR`. It rejects `--target-dir`,
`--manifest-path` / `-m`, `--config`, and a symlinked `target/` to keep cleanup local.
Use plain Cargo for other output paths or configuration overrides. Automatic cleanup
requires Cargo's valid, nonsymlinked `CACHEDIR.TAG`; older untagged output is left in place
with a message, and the build continues. The helper never creates a marker to authorize
deletion. Check these boundaries with `python3 scripts/check-build-helper.py`. Plain `cargo build`, `test`, `check`, and `clippy` do not run
the helper's cleanup.

The dev profile (also inherited by test) uses `debug = "line-tables-only"` and
`incremental = false`: backtraces keep file/line information while full debug symbols and
incremental caches no longer accumulate. Recompiling a changed crate can take longer.
For debugger sessions needing local variables, use `CARGO_PROFILE_DEV_DEBUG=2 cargo build`
(or `CARGO_PROFILE_TEST_DEBUG=2 cargo test`). These overrides create additional artifacts,
which the same size threshold eventually clears. Release optimization settings are unchanged.

## Testing

Four tiers: pure state (no terminal), `TestBackend` frames, property tests (proptest, for the
reflow layer and resize), and the automated pty smoke (`crates/carrel/tests/pty.rs`).

- **Tests first.** Every bug fix starts with a test watched failing against the current code.
  A property test that passes on its first run may be asserting nothing — break the
  implementation on purpose and watch it fail. Break-check every guard in both directions; a
  guard that errors out is a guard that passes (a `grep -E … -P` once reported ✓ while
  testing nothing).
- **Tests must never reach the real config or state.** `App::config_dir` and `App::state_dir`
  are `None` in constructors; `main.rs` sets them. A test once drove the real
  `config::save_root()` and every `cargo test` wrote `root = /tmp/...` into the developer's
  config.
- **pty smokes** set `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `XDG_CACHE_HOME` to a scratch
  dir. To exercise the real binary without a TTY:
  `( sleep 1; printf 'q' ) | script -qec "stty rows 20 cols 76; ./target/debug/carrel README.md" /dev/null`
  and check the output both enters (`ESC[?1049h`) and leaves (`ESC[?1049l`) the alternate
  screen. A detached pty reports 0x0 unless you set `stty` size. `TestBackend` will never
  tell you the loop spins at EOF; `carrel` refuses the TUI unless stdin and stdout are terminals.
  **`script` writes the whole command into its typescript's first line**, so a capture must
  drop it (`captured()` in `tests/pty.rs`) — the piped tests passed on that echo for a week
  while nothing piped was shown. Look for words, not phrases: ratatui skips unchanged blank
  cells with a cursor move, so `two arrived` on screen is `two`, a move, `arrived` in bytes.
- **A crash repro runs under `ulimit -c 1`**, set in a fresh shell (or
  `prlimit --core=1:1 <cmd>`). With systemd-coredump, `core_pattern` is a pipe, and the
  kernel skips a piped handler only for a core limit of exactly 1: `ulimit -c 0` still
  records every abort (and on a desktop that announces crashes, announces each one).
- **Esc and a key are two writes.** A terminal reads ESC and a letter arriving together as
  Alt-letter: a driver that sends `\x1bgg` in one write sends Alt-g, then `g`. Where no
  text is typed carrel reads Alt-g as Esc, but the first `g` goes with it. Send Esc, wait
  for its effect, then send the rest.
- **In a script under `pipefail`, never pipe into `grep -q`.** grep exits at its first
  match, the writer gets SIGPIPE, and the pipeline fails at random; both check scripts did
  this and reported a missing file once in a few dozen runs. Use `grep … >/dev/null`.
- **A pty test waits for the effect, never for a fixed delay.** Under load a click and
  the `q` after it arrive together and the app quits before acting, or a resize overtakes
  typed keys still queued. `pty_run_until` sends `q` only once the expected text is in the
  capture; the resize driver waits for typed text before resizing. Both flaky tests of
  2026-10 were these races, not app bugs.
- **Run the gates with the default `TMPDIR`.** Pointing it inside the repo breaks the home
  and picker tests: the fixtures land under a gitignored path (the `ignore` crate prunes
  them), the path contains `work` (which the filter tests type), and the path row's
  click columns move with the path's length.
- **Every core dump raises a desktop notification on the maintainer's machine.** Drive only
  a build that has the hang-up fix; never build an old revision just to compare.
- **Live resize regression:** `tests/pty.rs` launches the stdlib-only Python 3
  driver `tests/support/resize_pty.py` under `timeout`. It sends real `SIGWINCH`
  events and checks reconstructed screens, paste and search recall, OSC 52 copying, saved note contents,
  immediate input during shrink, and terminal restoration. It skips loudly without
  `python3`; the COPR spec carries `BuildRequires: python3` so it runs there too (its
  absence failed the first 2026.10.8 COPR build).
- **Session and stream PTYs:** `session_pty.py` checks Home and search recall through
  direct file, tutorial and pipe entries. `stream_pty.py` feeds malformed UTF-8 and checks
  navigation and clean exit. Both use the same small screen reconstructor as resize tests.
- **Distribution build roots have no `script`(1).** COPR's mock root lacks
  `util-linux-script` and nix's sandbox has none, so every pty test checks
  `script_available()` and skips loudly; `every_pty_test_skips_where_script_is_missing`
  fails the build if one does not. CI's gate runs on the self-hosted runner, which has
  `script`, so only a COPR or nix build shows the omission (2026.11.24 failed both).
- **Read a reaped child's output before asserting on it.** The Python drivers call
  `resize_pty.drain_after_exit` after `waitpid`: on a slow builder the reader writes its
  last frame and exits between two reads, leaving the alternate-screen exit unread (Fedora
  44 aarch64, 2026.11.24-2).
- **Mixed-input properties:** `src/input_sequence_tests.rs` exercises the real key dispatcher,
  paste, pointer input, resizes, rewrites and Back/Forward across files and retained pages.
  `tests/reader_documents.rs` composes incomplete Markdown and Unicode across arbitrary sizes.
  Raise `PROPTEST_CASES` for longer local runs; preserve genuine failure seeds. The hostile
  commit-message property in core explicitly runs 2,000 cases per invocation.
  `reader_documents` also checks truncated and growing Markdown with active search and
  bookmarks; its failure seeds go to `proptest-regressions/reader_documents.txt`.
- **Installer smokes** additionally override `HOME`. The dist shell installer writes four
  dotfiles (`~/.bashrc`, `~/.profile`, `~/.zshrc`, `~/.config/fish/conf.d/carrel.env.fish`);
  grep all four for the scratch path before and after.
- **Drift guards that fail the build:** help overlay vs keymap (exhaustive match in
  `keys.rs`), footer hints (an honesty test presses every hinted key through the real
  dispatcher — extend `probe()` when adding a hint), menus (shortcuts come from the keymap),
  man page vs help overlay and vs `.SS Mouse` (`tests/pty.rs`, `NOT_IN_MAN` is the
  deliberate-exemption list), completions vs `USAGE`, click targets
  (`every_registered_target_covers_the_thing_it_acts_on`), emoji cell widths
  (`tests/wide_cells.rs`), click geometry
  (`tests/measure.rs::clicking_a_column_lands_on_the_character_painted_there`).
- The conformance corpus is `crates/carrel/tests/corpus/*.md` with `conformance.rs`.
- **Look at the thing.** A wide table once lost its last two columns with every frame test
  green; it was found by reconstructing a real pty screen.

## Conventions

- **Measure before optimizing.** Profile before rewriting an algorithm; the first reflow cut
  was 50 ms/MB and the cost was allocation, not line breaking.
- **Decided questions stay decided** unless new evidence arrives (`docs/ARCHITECTURE.md`).
- **A new clickable thing registers itself; it is never re-derived** (`Targets` in `action.rs`).
- **A new key goes in the help tables, the man page (`contrib/carrel.1`), the completions,
  and the menus** — the guards above will tell you which one you forgot.
- **A help row is either a key or a sentence, and the list of sentences is written down**
  (`every_help_row_runs_its_key_or_is_known_to_be_a_sentence`): a row that names a key is a
  button that presses it, so a new row has to be classified.
- **A test that reopens a document reuses its state.** Positions and collapsed sections
  persist, so the second `pty_run` in one scratch folder resumes where the first stopped
  with the sections it collapsed. Run the control first, or give it a folder of its own.
- **One word per idea in anything the reader sees.** The 2026-09-21 pass settled the
  vocabulary: *collapse*/*expand* (never fold), *folder* (never directory, library, root,
  place or level), *heading bar* (never breadcrumb), *hint row* (never key hints or hint
  footer), *bookmarks* (never marks), *focus* (never spotlight), *text width* (never
  measure), *drawn ↔ text* for diagrams and math, *cards ↔ columns* for wide tables, *keep
  up with the end* (never follow — which means following a *link*). Internal identifiers
  keep their own names (`FoldToggle`, `library_root`, `breadcrumb.rs`); this rule is about
  strings, help rows, menu labels, notes, the man page and the README. **Nothing enforces
  it** — there is no compiler for prose — so check new strings against this list by hand.
- **`theme.rs` is the only file with a color.** Diff scopes go in the *container*
  highlighting pass, not the ordered one.
- **`block_rows` carries images, mermaid and math**; extend its `debug_assert`, never delete it.
- **Update `CHANGELOG.md` in the same change.** The top heading is per *release*: after a tag,
  new work goes under `## Unreleased`. Versions are CalVer `YYYY.M.D` (Eastern time,
  `TZ=America/New_York date +"%Y.%-m.%-d"`), which allows one release per day.
- **Update the markdown in the same commit as the change that dated it.** Stale docs are
  worse than missing ones. Dated records (`CHANGELOG.md`, specs, plans) are history and are
  not rewritten.
- US English in prose and code; existing identifiers keep their spelling.
- Committing and pushing finished work on `main` is standing permission; ask before anything
  that rewrites history or changes repo visibility. **Watch CI by SHA**, never
  `gh run list -L1` (it races and returns the previous commit's green run): resolve the run id
  from `headSha == $(git rev-parse HEAD)` first.

## Configuration and state (for reference)

- Config: `$XDG_CONFIG_HOME/carrel/config`, `key = value` lines. Keys: `max_width` (90),
  `hyphenate` (true), `theme`, `hints` (true), `titles` (false), `outline_margin` (false), `breadcrumb` (true),
  `sort` (`newest` | `name` | `read`), `preview` (true),
  `mouse` (true), `root`, `place` (repeats, newest first, capped at eight). Unknown keys ignored.
  The settings pane (`,`) shows all but `mouse`, `root` and `place` with their live values and
  prints the file's path; each row writes through the one existing writer for that setting, so
  the pane never becomes a second place persistence happens.
- State: `$XDG_STATE_HOME/carrel` — reading positions (`permille`, `words`; the old 3-field
  form still parses), bookmarks, and `folds` (which sections were left collapsed, by
  heading fragment), per document. `marginalia/<path-hash>.notes` stores
  notes/highlights with a canonical path guard; `.md` beside it is an explicit export.
  Tests inject scratch state directories. Piped notes stay in memory and export via
  the terminal clipboard; notes never write the document itself.
- Cache: `$XDG_CACHE_HOME/carrel` — the home-screen index (paths and mtimes only).
- `READING_WPM` (200, `carrel_state::text`, shared by both readers) is deliberately not
  configurable. The home list rescans no sooner
  than `RESCAN_EVERY` (2 s) after a walk ends, and otherwise waits `RESCAN_DUTY` (50) times
  what the last walk cost (the walker's clock plus the main thread's folding), capped at
  `RESCAN_MAX` (5 min) — `main.rs::rescan_pause`. A small tree keeps 2 s freshness; a
  100k-file tree idles near 2% of a core instead of 13%.
- A pipe is read to `stream::LIMITS` (64 MB or 2,000,000 lines) and re-parsed no sooner
  than `REPARSE_PAUSE` (3) times its last parse after it — `main.rs::reparse_due`.

## Releasing

1. Review the changelog, README, man page, completions, crate documentation and
   packaging recipes against the changes since the previous tag. Move the release
   notes out of Unreleased and update the workspace version, exact internal
   dependency pins, lockfiles, man-page date and recipe versions together.
2. Run the commands in **Commands** above, the MSRV check and the separate
   desktop build and tests. Audit both Cargo lockfiles. Both trees pull in
   unmaintained bincode 1.x through syntect's bundled syntax data. Recheck
   that dependency when updating syntect.
   Confirm the `ci` run on `main`'s head is green before tagging: the Release
   gate does not run the desktop job.
3. Commit the release changes, verify the release commit SHA and tag that commit
   with `v{version}`. Push the commit and tag. Follow the Release workflow for
   that SHA through its gate, six builds and publication.
4. Download the musl archive and checksum, verify the checksum, and run
   `./scripts/check-packaging.sh <archive>`. Verify that the deb workflow
   attached both Debian packages. Check that publish completed all three crate
   publications in dependency order, Homebrew, Nix, the checksum stamp and COPR.
5. For a failed build, inspect the failed job for that SHA before retrying.
   For downstream packaging failures after publication, rerun the failed job
   or dispatch the deb or publish workflow with the existing release tag.
   Check the registry and release assets before retrying a partially completed
   publication. Pull the checksum stamp from main and verify the published
   version in each destination. Test an unlocked `cargo install carrel` and
   exercise the release installer with `HOME` set to a temporary directory.
   Check that the rendered crates.io README links and images resolve.

Publication uses `CARGO_REGISTRY_TOKEN`, the tap write key `HOMEBREW_TAP_DEPLOY_KEY`
and `COPR_CONFIG` (the current COPR token expires 2027-02-12).
See `contrib/packaging/README.md` for the COPR command, .SRCINFO generation,
archive checks and release workflow maintenance.

Gotchas:

- `dist` **flattens every `include` entry** to the archive root (`contrib/carrel.1` → `carrel.1`).
  Nothing in CI builds the packaging recipes against a real archive; run
  `./scripts/check-packaging.sh <archive>` on the downloaded artifact before publishing a
  binary package.
- `release.yml` is hand-edited (SHA-pinned actions, a `gate` job). `dist-workspace.toml`
  has `allow-dirty = ["ci"]`; **never run `dist init`**, which unpins and deletes the gate.
  Its release step runs `gh release create --verify-tag` with **no `--target`**: with a
  target, `GITHUB_TOKEN` gets a 403 whenever a commit has landed on `main` since the tag
  (any non-head target needs the `workflows` permission). That failed v2026.10.21's run.
  `dist init` also deletes every comment in `dist-workspace.toml`.
- **`THIRD-PARTY-NOTICES` ships beside every binary.** The hyphenation data in
  `carrel-core/src/hyphen/` is MIT, BSD-3-Clause and all-permissive (the Portuguese
  BSD-3-Clause wants its notice in the materials shipped with a binary), so the file is in
  dist's `include`, the `.deb` assets, `%license`, both PKGBUILDs, the nix expression, and
  — as symlinks, which `cargo package` turns into files — in all three crates. The licence
  expression in `Cargo.toml` is repeated in every recipe. `check-packaging.sh` checks
  both, recipe by recipe. Each `hyph-*.txt` is hyph-utf8's txt file verbatim under a `%`
  header (upstream commit + the .tex source's header); the loader skips `%` lines, and the
  hyphen tests pin each file's data fingerprint to upstream's and require a recognized
  `SPDX-License-Identifier` line with the matching licence text. A new language needs its
  own pins, its own header and a row in `THIRD-PARTY-NOTICES`.
- **Relative links in the README break on crates.io** (resolved against `repository` +
  `path_in_vcs`). Use absolute URLs; the rendered readme is baked at publish time.
- `copr-cli status` on a running build blocks past a ten-minute tool timeout; poll in bounded
  batches. `uvx --from copr-cli copr-cli buildscm … --nowait` works here; poll
  `api_3/build/<id>` for its state. Never write a literal `%macro` in a spec comment — rpm
  expands macros in comments.
- The x86_64-apple-darwin release job once failed with `dist: command not found` and passed
  on rerun; if it recurs, pin the installer step.
- The README demo is a committed VHS script (`contrib/demo.tape`), not a recording. VHS
  `Type` strings cannot contain `\"`; the staging block must stay under `Hide` and export all
  three XDG dirs into a scratch dir before `carrel` starts.

Machine-local notes (tool inventory, credential locations, the private notes checkout) live
in the gitignored `CLAUDE.local.md`.


## Ghostmachine CI runners

Owner pushes, same-repository PR checks and x64 Linux release jobs use the
separate `ghost-ci-public` Ubuntu 24.04 VM on ghostmachine. Labels are
`[self-hosted, linux, x64, ghostmachine, build]`. Build jobs serialize inside
this VM; its filesystem, credentials and network are separate from private CI
and production. The runner has no host filesystem mounts or LAN access.

Native macOS and ARM release builds remain on free GitHub-hosted runners. dist picks
their images; `aarch64-apple-darwin` is pinned to `macos-15` in `dist-workspace.toml`
(`[dist.github-custom-runners]`) because GitHub retired the `macos-14` dist 0.32 chose,
and a retired image fails the job in a second and skips the publish.
External-fork PR jobs also use GitHub-hosted runners. Repository settings require
approval for **all external contributors**, including returning contributors;
this setting is essential because a fork can edit its own workflow routing.
Before approving a fork workflow, inspect its full workflow changes and ensure
no job targets `self-hosted`/`ghostmachine`. Do not approve a fork run that routes
code into the persistent VM. Workflow `if`/`runs-on` expressions alone are not a
security boundary against a modified fork workflow.

x64 release builds use a digest-pinned Ubuntu 22.04 container to preserve the
previous GNU libc baseline. Do not remove it when changing runner labels.
`release.yml` remains hand-edited: preserve runner routing, the container and
its dependency setup alongside the release gates and action SHA pins when
upgrading cargo-dist. `dist plan` retains all six release targets. Operations:
`work-bench/ghostmachine/ci-runners.md`.
