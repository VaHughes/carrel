# Contributing to Carrel

Thank you for wanting to. Carrel is small enough to understand in an afternoon, and it intends to
stay that way.

## The one rule that outranks everything

> There is exactly one authoritative coordinate space: a byte offset into a flattened, unwrapped
> display text (`Document.text`). Screen row, wrap column, and highlight rectangle are *derived*
> from `(document, width)` — recomputed on resize, never stored.

Every design decision follows from that sentence. The mechanical consequences are what
`blood run -- check-discipline` enforces: no UI dependency in the core, no ANSI escapes leaving
it, no width-dependent quantity in its public API, positions as byte offsets everywhere, a
terminal-free state machine (checked over everything it reaches), and a shared `state` package
with no UI dependency and no terminal geometry in its API. Color is a convention rather than a
check — the core emits semantic scopes and the frontend resolves them — so nothing mechanical
stops an RGBA value being added to the core's API. Don't.

Contributions are welcome **inside** the invariant. A change that stores a display coordinate,
adds a UI dependency to the core, or makes search state width-dependent will be declined however
good it looks, and `blood run -- check-discipline` — which CI runs — will usually decline it
before a human has to.

## The gates

These must be green before every commit. CI runs the same (`gate.yml`), on `main`, on every
pull request and on the release tag, since a tag push matches no branch:

```bash
blood run -- test               # blood check, blood test, blood lint
blood run -- check-discipline   # the architectural guard
blood run -- check-packaging    # what we publish still resolves
```

Put Blood on your PATH first: `export PATH="$(scripts/install-toolchain.sh DIR):$PATH"`
fetches the version that `blood/workspace.blood` pins and checks it. Lint may warn of two
things, both `sleep_in_test`; the task `test` fails on a third. With GTK 4 and WebKitGTK 6
installed, `blood run -- test --desktop` covers the desktop reader too. CI also drives its
real window; [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) has the command.

`blood run` in the root is the program in `scripts/`, itself in Blood; alone it lists its
tasks. After changing one of the two checks, run `blood run -- break-checks`: it breaks every
rule in a copy and sees each one reported. After changing a notice, a palette, the usage
text or the version, the generators' `--check` says what to run again.

`release.yml` is **hand-edited**: do not regenerate it with `dist init`, which would unpin
its actions and delete its gate. See
[contrib/packaging/README.md](contrib/packaging/README.md) if you are changing it or
bumping `cargo-dist-version`.

## Test it as the command, not just as a test

The gates prove the code is right; they do not prove it is what you are *running*. Make the
`carrel` on your PATH a symlink to your own build, so `blood run -- build` is the only install
step there is:

```bash
blood run -- build
ln -sfn "$PWD/target/blood/carrel" ~/.local/bin/carrel
```

A copied binary is the trap here. It goes stale on the next rebuild while still answering to
`carrel`, so a fix that is green in the tests appears to do nothing when you try it by hand —
which is a bug hunt for something already fixed. See
[Running your own build as `carrel`](README.md#running-your-own-build-as-carrel).

## How changes happen here

- **Tests first.** Every bug fix starts with a test that fails against the current code. If you
  did not watch it fail, you do not know what it tests.
- **Measure before optimizing.** Several of this repo's design decisions were settled by a
  benchmark overruling the spec. Claims about performance come with numbers or they are
  opinions.
- **Decided questions stay decided** unless new evidence arrives — the parser (a port of
  pulldown-cmark), the text storage (one string, no rope), the highlighter (syntect's rules and
  grammars, ported), and the one-coordinate-space rule were each researched at length. Open an
  issue with the new evidence before a PR that re-litigates one.
- **A new clickable thing registers itself; it is never re-derived.** Carrel is click-first,
  and the rule that keeps paint and hit-testing honest is: *if a thing's position depends only
  on `(cols, rows, flags)`, invert the geometry function that placed it; if it depends on the
  data being drawn, have the paint pass record its rectangle.* The second kind goes into the
  per-frame target registry (`Targets` in `action.blood`), pushed by the code that paints it, and
  is covered automatically by the test "every target covers what it acts on". Re-deriving
  a position in the hit-test is how a click lands one cell off its glyph, and no frame test can
  see that — it has already happened here once, thirteen columns wide.
- **A new gesture goes in the man page.** `contrib/carrel.1`'s `.SS Mouse` section names every
  one.
- **Specs and changelogs are part of the change.** Behavior changes update `CHANGELOG.md`;
  design-level changes get a short design doc reviewed in the PR.

## Scope guidance

Good first contributions: terminal quirks on hardware the maintainer does not have (image
protocols, wide-character edge cases), packaging, additional syntax-highlighting classification
prefixes, documentation that turned out to be wrong.

Talk first (open an issue) before: anything in `blood/core/src/layout_*`, anything touching positions, the
GTK frontend, or a new dependency — this project counts binary bytes and every dependency in the tree
is there on purpose.
