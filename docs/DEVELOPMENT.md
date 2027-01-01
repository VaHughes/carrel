# Development

## Toolchain

[Blood](https://blood-lang.org), at the version `blood/workspace.blood` pins, and Clang 16 or
later. Blood unpacks and runs from any folder:

```bash
export PATH="$(scripts/install-toolchain.sh ~/.cache/carrel-blood):$PATH"
```

downloads it, refuses an archive whose SHA-256 is not in `blood/toolchain.sha256`, and does
nothing when it is there already. A `blood` installed the usual way works too: it fetches the
pinned version by itself. There are toolchains for Linux on x86-64 and ARM and for macOS on
Apple silicon; none for an Intel Mac, which is built for from Apple silicon.

**Bumping it** is one commit: `toolchain` in `blood/workspace.blood`, then `blood pkg update`
for `blood/package.lock`, the root's `workspace.blood`, the sums of the three
archives in `blood/toolchain.sha256`, and the version and sums in `PKGBUILD-carrel` (and its `.SRCINFO`), `carrel.spec` and
`carrel-package.nix`. `check-packaging` names any that was missed. Copy Blood's own license
texts into `blood/notices/blood/` again and run `blood run -- notices`. Blood is pre-alpha: expect
the language to have changed, and read its release notes first.

Blood builds for a recent processor unless told otherwise. The tasks below build Carrel with
`BLOOD_CPU=generic`; a bare `blood build` does not, and what it makes stops with "illegal
instruction" on an older machine.

## Commands

```bash
blood run -- test                      # blood check, test and lint: the gate
blood run -- test --program            # only the tests that drive the built program
blood run -- test --desktop            # with the desktop reader; wants GTK 4 and WebKitGTK 6
blood run -- test --window             # only the tests that drive the built desktop reader
blood run -- check-discipline          # the architectural guard
blood run -- check-packaging [FILE]    # recipes, versions, notices and pins against each
                                       # other; FILE is a release archive or a .deb
blood run -- break-checks              # break every rule of those two, and see it reported
blood run -- build [--desktop] [--dev] # target/blood/carrel, or target/blood/carrel-gtk and
                                       # its library in target/blood/carrel-gtk-page
blood run -- install [--desktop]       # into PREFIX, DESTDIR
target/blood/carrel <FILE> [PATTERN]
vhs contrib/screenshot.tape            # re-render assets/screenshot.png
vhs contrib/demo.tape                  # re-render assets/demo.gif (needs vhs + ttyd)
```

`blood run` in the root of the repository is the program in `scripts/`; alone it lists its
tasks, and `blood run -- TASK --help` says more. It is a package of its own, outside the
workspace in `blood/`, because Blood opens no workspace before its packages are there, and a
build without a network has to unpack them first. So it may depend on nothing but Blood and
`blood/generate`, which wants no package, and it is run from the root, not from `blood/`. The first run after a change compiles it, in
a second or two. The one shell script is `scripts/install-toolchain.sh`, which fetches Blood.

`.github/workflows/gate.yml` runs `test` and the two checks. `ci.yml` calls it on
`main` and on pull requests, and `release.yml` on the tagged commit before building anything.
`ci.yml` also runs `test --desktop` and `test --window`. Each window test starts a display
and a session bus of its own (Xvfb and dbus-daemon, and setpriv to end them with the test),
so nothing of the desktop you sit at is touched. With `CARREL_SHOTS=/whole/folder` they leave
pictures there, one of every failure among them.

While working on one package, `blood test NAME` from `blood/` is quicker, but it runs whatever
*depends on* NAME too, the desktop reader included. `blood lint` exits 1 on a warning and 0 on
advice alone; `test` lets exactly two warnings pass, both `sleep_in_test`.

Do not run the tests as root: one makes a folder it may not read, and root may.

**Generated files** are committed. `blood/generate` writes them, run from `blood/`:

```bash
blood run generate.main -- pages       # usage text, tutorial, version
blood run generate.main -- palettes    # from carrel/palettes.toml
blood run generate.main -- data        # the desktop reader's style, icons, fonts
blood run generate.main -- hyphens     # from hyphen/patterns
blood run generate.main -- bindings    # GTK's C functions, from gtk/symbols.txt and the GIR files
blood run generate.main -- unicode     # from three Rust crates in cargo's registry
blood run generate.main -- words       # from one of them
blood run generate.main -- layouts     # writes nothing: has Clang hold blood/gtk to C's headers
```

With `--check` nothing is written, and the status is 1 if a file is stale. `bindings` and
`layouts` want the development files of WebKitGTK 6 and of GTK 4.22 or later. `check-packaging`
checks the first four. `blood run -- notices`, in the root, writes `THIRD-PARTY-NOTICES`.

When scripting the gates, run each as its own `;`-terminated command with an echoed marker and
gate on exit codes: `set -e` does not abort on the left side of `&&`, and `grep -c` exits 1 on a
zero count. After any multi-part scripted edit, grep the written file for each piece.

**Comparing with the Rust version.** The oracles, which build the Rust and hold the
Blood to it, are in the tag `rust-final` with the Rust; `blood/PORTING.md`, "The oracles,
afterwards", says how to run them on what is here now.

## Running your own build

Symlink, never copy: a copied binary goes stale on the next rebuild while still answering to
`carrel`.

```bash
blood run -- build
ln -sfn "$PWD/target/blood/carrel" ~/.local/bin/carrel
```

`carrel-gtk` finds its library from where the program really is, so a link to it works too.
A bare `blood build` of either half leaves the other as it was: use `blood run -- build --desktop`.

Deleting `target/` breaks the link until the next build. The maintainer field-tests
continuously, so rebuild after every user-facing change.

## Testing

Pure state, with no terminal; frames painted into a `Screen` and read back; properties over
random documents and widths; golden tests, which hold what the Rust version answered; and the
real programs, on a pseudo-terminal and in a window.

- **Tests first.** Every bug fix starts with a test watched failing against the current code.
  A property test that passes on its first run may be asserting nothing — break the
  implementation on purpose and watch it fail. Break-check every guard in both directions; a
  guard that errors out is a guard that passes (a `grep -E … -P` once reported ✓ while
  testing nothing).
- **Tests must never reach the real config or state.** `App.config_dir` and `App.state_dir`
  are `None` in a new `App`; `carrel.start.open` sets them. A test once saved a folder the
  real way, and every test run wrote `root = /tmp/...` into the developer's config.
- **The finished program is tested from outside** in `blood/program_tests`: on a
  pseudo-terminal of the test's own size, with its own `HOME` and folder, by keys, clicks,
  signals and pipes. `blood run -- test` builds it first. For one test:
  `CARREL_PROGRAM=/whole/path blood test --tag program -k 'words of its name'`. Without
  that variable each of them fails, so a bare `blood test` wants `--skip-tag program`, and
  `--skip-tag window --skip-tag built` too. How the harness works is in `blood/PORTING.md`,
  under "The finished program, from outside".
- **The desktop reader is tested from outside** in the same package, tag `window`: keys, clicks
  and drops in, and window titles, the clipboard, files, pixels and its debug log out. One test:
  `CARREL_GTK_PROGRAM=/whole/path blood test --tag window -k 'words of its name'`.
- **After a change to `term/` or `gtk/`** run `blood test --tag built` in `blood/`. It builds two
  small programs and tries what a reader cannot be made to do: a trap, a signal while it is
  busy, a hostile page, 150 windows made and thrown away. No task and no CI job runs it.
- **To try a build by hand without a terminal**, set `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and
  `XDG_CACHE_HOME` to a scratch folder and run
  `( sleep 1; printf 'q' ) | script -qec "stty rows 20 cols 76; ./target/blood/carrel README.md" /dev/null`.
  Look for words, not phrases: unchanged blank cells are skipped with a cursor move, so
  `two arrived` on screen is `two`, a move, `arrived` in bytes.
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
  typed keys still queued. `shows` waits for what the screen is to say, and `frames` for the
  program to have acted where there is nothing to see. A test that wants a file waits for
  the file.
- **Run the gates with the default `TMPDIR`.** Pointing it inside the repo breaks the home
  and picker tests: the fixtures land under a gitignored path (the walk prunes
  them), the path contains `work` (which the filter tests type), and the path row's
  click columns move with the path's length.
- **Every core dump raises a desktop notification on the maintainer's machine**, so do not
  drive a build that is known to crash.
- **Installer smokes** additionally override `HOME`. The dist shell installer writes four
  dotfiles (`~/.bashrc`, `~/.profile`, `~/.zshrc`, `~/.config/fish/conf.d/carrel.env.fish`);
  grep all four for the scratch path before and after.
- **Drift guards that fail the build:** help overlay vs keymap, footer hints (a test presses
  every hinted key through the real dispatcher), menus (shortcuts come from the keymap), and
  the flags of `--help` vs the man page and the completions (`check-packaging`).
- The conformance corpus is in `blood/carrel/src/conformance_doc_tests.blood`, its tests beside it.
- **Look at the thing.** A wide table once lost its last two columns with every frame test
  green; it was found by reconstructing a real pty screen.

## Conventions

- **Measure before optimizing.** Profile before rewriting an algorithm: the first reflow was
  slow for its allocations, not for its line breaking.
- **Decided questions stay decided** unless new evidence arrives (`docs/ARCHITECTURE.md`).
- **A new clickable thing registers itself; it is never re-derived** (`Targets` in `action.blood`).
- **A new key goes in the help tables, the man page (`contrib/carrel.1`), the completions,
  and the menus** — the guards above will tell you which one you forgot.
- **A help row is either a key or a sentence, and the list of sentences is written down**
  ("every help row runs its key or is known to be a sentence"): a row that names a key is a
  button that presses it, so a new row has to be classified.
- **A test that reopens a document reuses its state.** Positions and collapsed sections
  persist, so a second run of the program in one scratch folder resumes where the first stopped
  with the sections it collapsed. Run the control first, or give it a folder of its own.
- **One word per idea in anything the reader sees.** The 2026-09-21 pass settled the
  vocabulary: *collapse*/*expand* (never fold), *folder* (never directory, library, root,
  place or level), *heading bar* (never breadcrumb), *hint row* (never key hints or hint
  footer), *bookmarks* (never marks), *focus* (never spotlight), *text width* (never
  measure), *drawn ↔ text* for diagrams and math, *cards ↔ columns* for wide tables, *keep
  up with the end* (never follow — which means following a *link*). Internal identifiers
  keep their own names (`FoldToggle`, `library_root`, `breadcrumb.blood`); this rule is about
  strings, help rows, menu labels, notes, the man page and the README. **Nothing enforces
  it** — there is no compiler for prose — so check new strings against this list by hand.
- **`theme.blood` is the only file with a color.** Diff scopes go in the *container*
  highlighting pass, not the ordered one.
- **What is drawn in place of its text has its height from `App.relayout`**, which hands
  `Layout.build` the rows of images, diagrams and math (`overrides`). A new kind goes in there.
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
- `READING_WPM` (200, `carrel_state`, shared by both readers) is deliberately not
  configurable. The home list rescans no sooner
  than `RESCAN_EVERY_NS` (2 s) after a walk ends, and otherwise waits `RESCAN_DUTY` (50) times
  what the last walk cost (walking, and taking in what it found), capped at
  `RESCAN_MAX_NS` (5 min) — `rescan_pause`. So walking takes at most a fiftieth of the time.
- A pipe is read to `stream.LIMITS` (64 MB or 2,000,000 lines) and re-parsed no sooner
  than `REPARSE_PAUSE` (3) times its last parse after it — `reparse_due`.

## Releasing

1. Review the changelog, README, man pages, completions and packaging recipes against the
   changes since the previous tag. Move the release notes out of Unreleased.
2. `blood run -- stamp-version VERSION` writes the version wherever it stands: `blood/VERSION`,
   the programs, both man pages, `dist.toml` and the recipes. Add the `%changelog` entry in
   `carrel.spec` by hand.
3. Run the commands in **Commands** above. Confirm the `ci` run on
   `main`'s head is green before tagging: the release gate does not run the desktop job.
4. Commit, and tag that commit `v{version}`. Push the commit and the tag. Follow the Release
   workflow for that SHA through its gate, six builds and publication.
5. Download the musl archive and its checksum, verify it, and run
   `blood run -- check-packaging <archive>`. Verify that the deb workflow attached both Debian
   packages, and that publish finished Homebrew, Nix, the checksum stamp and COPR.
6. For a failed build, inspect the failed job for that SHA before retrying. For a packaging
   failure after publication, re-run the job, or dispatch the deb or publish workflow with the
   tag. Pull the checksum stamp from main and verify the published version in each
   destination. Exercise the release installer with `HOME` set to a temporary folder.

Publication uses the tap write key `HOMEBREW_TAP_DEPLOY_KEY` and `COPR_CONFIG` (the current COPR
token expires 2027-02-12). See `contrib/packaging/README.md` for the COPR command, .SRCINFO
generation, archive checks and release workflow maintenance.

Gotchas:

- `dist` **flattens every `include` entry** to the archive root (`contrib/carrel.1` → `carrel.1`).
- dist knows nothing of Blood. `dist.toml` describes Carrel to it as a program some command
  builds, and the command is `blood run -- build --dist`.
- `release.yml` is hand-edited (SHA-pinned actions, the `gate` job, containers, the steps that
  install Blood). `dist-workspace.toml` has `allow-dirty = ["ci"]`; **never run `dist init`**,
  which undoes all of it and deletes every comment in `dist-workspace.toml`.
  Its release step runs `gh release create --verify-tag` with **no `--target`**: with a
  target, `GITHUB_TOKEN` gets a 403 whenever a commit has landed on `main` since the tag
  (any non-head target needs the `workflows` permission). That failed v2026.10.21's run.
- **`THIRD-PARTY-NOTICES` ships with every program.** `blood run -- notices` writes it from the
  `NOTICES` and license files in `blood/`, and `check-packaging` fails when it is stale or a
  recipe leaves it out. Whatever is newly ported or embedded brings its notice into `blood/`,
  and its license into `license` in `dist.toml` and the recipes.
- **Relative links in the README break** wherever it is shown without its repository. Use
  absolute URLs.
- `copr-cli status` on a running build blocks past a ten-minute tool timeout; poll in bounded
  batches. `uvx --from copr-cli copr-cli buildscm … --nowait` works here; poll
  `api_3/build/<id>` for its state. Never write a literal `%macro` in a spec comment — rpm
  expands macros in comments.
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

Native macOS and ARM release builds remain on free GitHub-hosted runners. A Mac job
cancelled as "not acquired by Runner" found no machine free: `gh run rerun ID --failed`. dist picks
their images; both Mac programs are built on `macos-15`, pinned in `dist-workspace.toml`
(`[dist.github-custom-runners]`) because GitHub retired the `macos-14` dist 0.32 chose,
and a retired image fails the job in a second and skips the publish.
External-fork PR jobs also use GitHub-hosted runners. Repository settings require
approval for **all external contributors**, including returning contributors;
this setting is essential because a fork can edit its own workflow routing.
Before approving a fork workflow, inspect its full workflow changes and ensure
no job targets `self-hosted`/`ghostmachine`. Do not approve a fork run that routes
code into the persistent VM. Workflow `if`/`runs-on` expressions alone are not a
security boundary against a modified fork workflow.

The Linux builds run in digest-pinned containers: AlmaLinux 8 for the GNU programs, which sets
their glibc floor to 2.28, and Ubuntu 24.04 for the static musl ones. The gate runs in
Ubuntu 24.04 too, so the machine itself needs only docker. `release.yml` remains hand-edited:
preserve runner routing, the containers and their setup, the release gate and the action SHA
pins when upgrading dist. `dist plan` retains all six release targets. Operations:
`work-bench/ghostmachine/ci-runners.md`.
