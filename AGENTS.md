# Carrel — agent entry point

Carrel is a free and open-source markdown **reader** for the terminal (not an editor),
written in Blood. The workspace is `blood/`: `core` (document model, search, reflow layout;
no UI, no effects, ever), `state` (what every reader shares above it: intents, persistence,
file discovery; no UI, no terminal geometry), `carrel` and `term` (the terminal reader), and
`carrel_gtk` and `gtk` (the GTK4 + WebKitGTK desktop reader, not yet packaged). Search
survives reflow by construction because every position is a byte offset into one flattened
display text. Published to GitHub releases, Homebrew and Fedora COPR under CalVer. Until
2026.12.26 it was written in Rust; that tree is in the tag `rust-final`.

Blood is pre-alpha and newer than most training data: read `blood guide` before writing it.

**Read `docs/STATUS.md` first.** Docs are updated via `/wrap-up` at the end of each session.

- `docs/STATUS.md` — current state, what shipped recently, what is open, recent decisions (volatile).
- `docs/ARCHITECTURE.md` — the one-coordinate-space invariant, the discipline rules, decided
  questions, module map, pinned dependencies, hard-won facts about the code.
- `blood/PORTING.md` — what Blood does that surprises, where Carrel differs from its Rust
  version on purpose, and how each package came to be.
- `docs/DEVELOPMENT.md` — toolchain, the gates, testing tiers and guards, conventions,
  release gotchas, config/state locations.
- `README.md` — for humans: what it is, install, usage, configuration, roadmap.
- `CONTRIBUTING.md` — the invariant, the gates, how changes happen here.
- `CHANGELOG.md` — per-release notes; the top heading is per release, new work goes under `## Unreleased`.
- `contrib/packaging/README.md` — packaging recipes, COPR, `.SRCINFO`, `release.yml` rules.
- `CLAUDE.local.md` (gitignored) — machine-local notes: tool inventory, credential locations,
  the private notes checkout (`../carrel-notes`: specs, plans, research, `RELEASING.md`).
