# Architecture

Carrel is a markdown **reader** (not an editor) with two shared crates, a terminal frontend and a GTK4 desktop reader.

```
crates/carrel-core/   document model · search · layout primitives.  NO UI DEPENDENCIES, EVER.
crates/carrel-state/  what every frontend shares above the model: the intents a reader can
                      ask for, persistence, file discovery.  No UI dependencies, no terminal
                      geometry in its API.
crates/carrel/        the released terminal frontend (ratatui).
frontends/carrel-gtk/ the GTK4 + WebKitGTK desktop reader, built separately, not yet packaged.
```

The three crates under `crates/` link in-process and release in lockstep from one tag, each pinning the others
exactly — the shape research.md Q29/Q33 (private notes) found holding up wherever two
frontends ship.

The full spec (position types, data structures, algorithms, the resize path, a 20-item
"do not do this" list keyed to failures in real editors) is `docs/architecture.md` in the private
notes repo, checked out at `../carrel-notes` on the maintainer's machine. Read it before
touching `carrel-core`. Design specs and plans for each feature slate live there too, under
`docs/superpowers/{specs,plans}/`.

## The rule that outranks everything

> There is exactly one authoritative coordinate space: a byte offset into a flattened,
> unwrapped display text (`Document::text`). Screen row, wrap column, and highlight rectangle
> are *derived* functions of `(document, width)` — recomputed on resize, never stored. A
> search hit recorded at width 80 is bit-for-bit the same value at width 40.

Everything follows from that sentence. Search state cannot be invalidated by reflow because no
search state is ever expressed in display coordinates. That is what makes the headline feature
(search that survives reflow and resize) possible, and why the two mdfried bugs this project
exists to not have (#52, #53) cannot occur here.

## The non-negotiable disciplines

Every project surveyed during research that planned a second frontend for "later" never got
one — the first frontend's assumptions calcified into the core (Helix's own architecture doc
records exactly this). Hence:

1. **No sized layout type in `carrel-core`'s public API.** `fn height() -> u16` is the shape
   that killed Helix's view layer. `Node::indent: u16` is fine — it is width-*independent*.
2. **Positions are byte offsets.** Never line numbers, never pixels. Scroll position is a
   `DocByte` anchor; the row is a derived cache.
3. **The core emits semantic scopes and tokens, never ANSI and never RGBA.** Each frontend maps.
4. **Share the intents, bind keys and pointer per frontend.** The shared vocabulary is
   `carrel_state::intent::Intent`: everything a reader can ask for, addressed by the document
   (a doc byte, a block, a heading, a link, an index into a list the document or library
   defines). The terminal's `Action` is every intent plus its own chrome — anything carrying
   a cell, a visual row or a row count, or driving a surface only the terminal draws (its
   menus, the scrim, the hint row, the key sheet, the settings rows, the palettes, the
   measure in cells). `From<Intent>` and `Action::intent()` are exhaustive both ways, so a
   new action does not compile until it is classified.
5. **Never let the TUI dictate a core type.**
6. **The TUI's state machine is terminal-free.** `action`, `app`, `layout`, `view`, `home`,
   `keymap`, `menu`, `footer`, `breadcrumb`, `status`, `peek`, `cli`, `plain`, `ansi`,
   `images`, `diagrams`, `math_art` and `annotation_state` compile without ratatui or
   crossterm, so behavior is tested with no terminal. They are still shaped by it (`App` is
   sized in cells), which is why they are not in `carrel-state`: a crate boundary blocks
   dependencies, not shapes. What the keys are called is data in `keymap.rs`; `keys.rs` is
   only the key-event dispatcher.
7. **`carrel-state` is UI-free and geometry-free.** No UI or frontend dependency, no ANSI, no
   cell pair, rectangle or `u16` named for a cell, and no `u16` at all in the intents. The one
   exemption is a terminal config key stored in the shared file in the terminal's unit, and
   it is marked where it is (`// discipline: terminal key`).

`./scripts/check-discipline.sh` enforces 1–4, 6 and 7 mechanically. Rule 6 checks the whole
closure, not only direct imports: no terminal crate named on any non-comment line of a listed
module, and every `crate::` (or top-level `super::`) edge from one lands on another (or on a
name re-exported from `carrel-state`). Rules 1 and 7's dependency halves ask `cargo tree`,
not the manifest, so a table-form, renamed or transitive UI dependency is caught too, and a
cargo that cannot answer fails the check. Until 2026-10-31 it grepped for a direct `use ratatui` and passed while `app`,
`footer` and `menu` reached crossterm through `keys` (research.md Q29). Every check has been
verified to fail on an injected violation. Comment lines are skipped, because the docs
necessarily name what the rules forbid. Color (rule 3's RGBA half) is a convention, not a
check.

## Decisions already made — do not relitigate

Each was researched at length; the reasoning and runner-up are recorded in the private notes
(`idea.md`, `architecture.md`, `NAMING.md`). Open an issue with new evidence before a PR that
reopens one.

| Decision | Outcome |
|---|---|
| Language | **Rust.** Runner-up Zig (no byte-offset parser, pre-1.0 churn) |
| Parser | **pulldown-cmark**, for per-event byte offsets *including inlines*. comrak gives line/column only and was reversed out |
| Architecture | **One core crate + independent frontends**, seam **below** layout |
| GUI toolkit | **GTK4 shell + WebKitGTK 6 content view** (`gtk4-rs` + `webkit6`), floor WebKitGTK 2.44 |
| Sequencing | **Terminal first**. The desktop preview opens local files using the shared model |
| Scrollbar vs O(1) resize | **Keep the scrollbar.** Eager O(N) height pass behind a 40 ms debounce — confirmed by measurement (11 ms/MB ASCII, 31 ms/MB CJK; resize 15.4 ms per `App::on_resize` on a 1 MB corpus). Input bypasses the debounce to refresh dimensions before dispatch. The estimate-then-refine fallback stays unwritten |
| Highlighting | **syntect**, not tree-sitter (0.8 ms load vs 37.9 ms per language). `regex-fancy` engine, because `regex` is already linked and onig's C toolchain breaks on GCC 15 / Fedora 42 / musl / wasm |
| Text storage | **`String` + line-start index. No rope** — the document is read-only |
| Windows | **Declined** (nobody here can field-test a Windows terminal). Six unix targets are the full set |
| Remote URLs / fetching | **Never.** No HTTP client, no TLS library in the tree; `cargo tree` is the audit. Clicking a URL copies it; carrel never spawns a browser |
| GUI search mapping | Settled: the core search API is frozen as byte ranges, which is exactly what a DOM-range mapping needs (segment table from a core HTML emitter, CSS Custom Highlight API) |
| Row cache | **None, on purpose.** Re-wrapping visible blocks costs ~40 µs a frame. Do not add one without a measurement that demands it |

## carrel-core

| Module | What it is |
|---|---|
| `position.rs` | `SrcByte` / `DocByte` / `NodeId` / `BlockIdx` / `Affinity`. Every position is a u32 byte offset by design (`cast_possible_truncation` is allowed for this reason; non-position narrowing casts use `u16::try_from`). |
| `document.rs` | The display-text model with the **doc-to-source provenance table** (`Prov`) — the part no editor has, because editors have source space == doc space and a markdown reader does not. Paragraphs, headings, code, lists, quotes, tables, rules, inline style, frontmatter metadata cards, definition lists, footnotes, GFM alerts, `<details>`, wikilinks, `www.` and bare `http(s)://` autolinks (the URL taken from the source where smart punctuation rewrote the text; one cut short by markup stays text), attached `^sup^`/`~sub~`, inline `#tags` (`Document::tags`: doc ranges found after the parse over the whole display text, so a split run cannot cut one; the text is untouched). The pulldown-cmark event match has **no catch-all**: a parser bump that adds a variant fails to compile rather than silently dropping a construct. |
| `search.rs` | Complete per spec. `Matches` holds no row/column/width/block. `intersecting()` implements the wrap-affinity rule as two half-open comparisons. `content_pattern` keeps grep (home-screen `/`) and reader matching identical. Measured: 648 µs for a 3-char literal over 1 MB; 0.74 ms per keystroke. |
| `source_filter.rs` | `SourceFilter::may_match`: could the reader find this needle in this file, answered from the source without building a document. A superset test — `false` only when the reader's `search` finds nothing in `Document::parse(src)` — in three passes: the reader's own pattern; a loose pattern (one piece per displayed character, each also any entity, with a gap between any two that absorbs every construct the parser hides: markup, tags, comments, link destinations, reference labels and definitions, wikilink targets, task boxes, list numbers, fence info strings, dropped table cells); and the same loose pattern over `math_view(src)`, the source with each inline math span replaced by its rendering, for a file that can hold inline math. `math_view` depends on the source alone, so a caller keeps it per file. The property test cuts needles out of parsed display text and asserts the filter passes the source. |
| `layout/` | The reflow layer. `units.rs` = all Unicode (UAX #14 break units, measured, width-independent); `pack.rs` = all fitting (never sees a string, so its invariants are testable against hand-built units); `mod.rs` = public API and the 64 KiB chunker. **Wrapping uses the same `wrap`** — what differs is the fit: code carries a continuation marker + hanging indent, tables arrive pre-aligned from parse, images/mermaid/math wrap their alt text while their real heights are a frontend override (`block_rows`). `proptests.rs` holds the property tests. |
| `hyphen/` | Where a word may be divided, and whether this document's words should be. Liang's algorithm over ten of TeX's hyph-utf8 pattern sets — en-us, de-1996, fr, es, it, pt, nl, da, nb (for `no`/`nb`/`nn`), pl — each embedded unmodified with its licence header (all-permissive, MIT, or BSD-3; LPPL-only sets such as Swedish and Russian are deliberately absent; `THIRD-PARTY-NOTICES` collects them), each trie built lazily on first use; no dependency. Verified against an independent implementation (Typst's `hypher`) over 61k Wikipedia words, identical except the exception lists. `word_in` is the narrow rule for what divides at all (a free-standing lowercase word of six letters or more in the language's own alphabet; German alone may open with a capital; French and Italian keep elision because their patterns score the apostrophe); `hyphenation_for` decides per document — a `lang:`/`language:` in the frontmatter (BCP 47 primary subtag; one without patterns, or `de-1901`, is `Off`, never English), else `reads_as_english` (function-word share of the first 2,000 prose words, inline code excluded: English measured 10–18%, thirteen other languages ≤ 0.2%, threshold one word in sixteen — and almost no word with a non-ASCII letter, which is what catches a German note quoting English). Only English is ever inferred. Everything fails toward *not dividing*. |
| `highlight.rs` | syntect scopes classified into semantic `TokenKind`s (including `Inserted`/`Deleted`/`Meta` for diffs). **Lazy** — `Document::tokens(b)` on first paint; parse-time highlighting would cost a code-heavy document ~100 ms. Two-pass classification (containers before innermost specificity); use `Scope::is_prefix_of`, never `build_string`. |
| `hidden.rs` | The characters that are drawn as nothing and can carry text nobody sees: tag characters (U+E0000–E007F) and the interlinear annotation controls (U+FFF9–FFFB). The parser leaves them out of `Document::text` (`Builder::push`, with provenance kept across each dropped run), so search, selection, copy, layout and printing read what is shown; `strip` is asked wherever other text leaves (cells, clipboard, printed names). Only the three subdivision flags are kept. Bidi controls, joiners, variation selectors and the soft hyphen are deliberately not here. |
| `math.rs` | LaTeX via `pulldown-latex` (pinned `=0.8.0`) to a cell-free `MathExpr`. Inline math enters `Document::text` already rendered — the display text is authoritative. |
| `diff.rs` | Turns a unified diff or `git log -p` into markdown — a heading per commit and per file, hunks as `diff` fences — so folding, breadcrumb, outline and search work on diffs with no new code. Detection never touches a `.md` file. |

Word-level diff emphasis lives in `highlight/diff_words.rs`: a bounded LCS over
Unicode word boundaries within adjacent removal/addition runs splits the line tokens
into semantic `InsertedWord` / `DeletedWord` ranges. It never rewrites display text.

Key facts that are easy to get wrong:

- **A hyphen is a fact about a row, never a character in the text.** `wrap_with` sets
  `RowKind::Text { hyphen }` on a row that ends inside a divided word and reserves one cell for
  the mark; the frontend draws it. A divided row is the one break with **no gap**: its `doc.end`
  is the next row's `doc.start`. The packer still never sees a string — it asks a `divide`
  closure for a head that fits and decides the geometry itself (the hole must be at least
  `max(4, avail / 8)` cells, never a line's last word, never a third row running — the author's soft hyphens count toward
  that and are never refused for it). Only rows
  narrower than `NARROW_BELOW` (70) are considered, judged per logical line, so a nested list
  item in a wide window qualifies. Plain `wrap` never divides by a language's patterns.
  Measured: +12% on the height pass at 40 columns, nothing at 80.
- **A run wider than the whole row is cut by the packer, on the packer's terms.** `pack` asks a
  `split` closure only for a unit that misses an EMPTY row, and again for its tail until what is
  left fits; an answer whose head does not fit with its mark, or makes no progress, is not
  believed and the unit is placed whole (a lone wide cluster overhangs, as ever). The closure
  (`units::split`) divides a word of the document's language at its latest pattern point
  (`hyphen: true`), else cuts at a cluster boundary and reserves a cell for a continuation mark
  (`RowKind::Text { split }`, painted `↩`, dim) — except on a code line, whose next row already
  carries `↳`, and on a one-cell row, which has no cell to give. Like the hyphen, the mark is in
  no text and the cut leaves no gap.
- **Output that leaves the screen lays out under a `Division`** (`wrap_divided`). The screen is
  `Division::Fill` — everything above. `--plain` (and `--render` under `NO_COLOR`) is
  `Division::Never`, `fmt`'s rule: `units::whole_words` joins units across the author's soft
  hyphens so a soft-hyphenated word packs whole, no word is divided to fill a row, and `split`
  answers `None`, so a run wider than an empty row is placed whole on a row of its own and
  overhangs — no row is ever marked, and nothing is added. Styled `--render` is
  `Division::Overwide`: the same line breaks, except that a run wider than the whole row is cut
  as the screen cuts it (`units::split_whole`: its latest soft hyphen that fits with the hyphen,
  else `split`), and the frontend writes the mark faint. Neither linear mode cuts a code line —
  its mark is the next row's `↳`, in cells linear output prints as the code's indentation.
- **Table alignment happens at parse, not at paint.** Column widths are max-content display
  widths (width-independent), cells pad with synthetic spaces in the display text, every visual
  row is one contiguous doc range. The `│` separators are paint-time decoration. The synthetic
  `\t` between cells marks a cell boundary; the card view finds cells through `Table::cell_starts`.
- **The frontmatter card is aligned at parse too.** The blanks after each key's separator are
  padded so every value starts in ONE column (`value_col`: the widest key + gap + separator,
  the key capped at 16 cells, plus a space), and the reflow layer hangs a wrapped value under
  that column — or, too narrow for one, stacks the key over its value. The card's rows are
  ordinary rows painted by `paint_row`; only the `╭ │ ╰` rule is decoration (`╶` for a
  one-row card). `meta_split` is the one "which lines are keys" predicate that parse, layout,
  paint, the hyphenation language check and the frontend's tag and title scans share, and it
  takes the block's `MetaFormat`: YAML splits at `:`, TOML at `=`, never at the other's.
  Alignment is decided per line, so a CRLF file — whose `\r`s pulldown-cmark drops — still
  aligns, with exact provenance. (The padding used to be added at paint, so the painted card
  disagreed with the layout that counted its rows.) The body is shown **raw** — no
  sub/superscript, entities or smart punctuation — so its text differs from its source only by
  that padding and expanded tabs, each a run of its own; `Document::copy_text` gives both back.
- **Whether a file HAS frontmatter is `carrel_core::frontmatter(src)`**, the function the
  parser itself takes its frontmatter events from: only at the very start (after a BOM), as
  pulldown-cmark decides it, parsing nothing past the closing fence. The tag scan, the home
  list's titles and anything else reading frontmatter without a `Document` go through it
  (`scan::read_front`), so a scan cannot index a block the reader shows as a rule.
- **Tabs are expanded at parse, not at layout** — a tab's width depends on its column, which the
  per-cluster `WidthFn` cannot express.
- **`Event::Text` is not always a source substring** (entity decoding, smart punctuation change
  byte lengths). This is why `Prov` exists; `doc = src - block_start` is false.
  Search bridges smart punctuation in the PATTERN, never the text: `search::fold_punctuation`
  widens `'` `"` `...` `--` `---` (and their typographic forms) into classes holding both
  spellings. The home grep's SOURCE filter is `source_filter::SourceFilter`, which also
  passes a file whose display spells the needle through an entity, across markup or block
  structure, or in rendered inline math. The
  grep then counts by parsing the file and running the reader's own `search` — a hyphen run
  becomes however many dashes the parser decides (`---` is `—`, holding no `--`) except in
  code, which no source pattern can tell apart. A lone `-` is not widened — the parser never
  makes a dash from one. A text holding a soft hyphen (U+00AD) gets `content_pattern_soft`,
  which allows one between any two needle characters; only such a text pays for it (the
  allowance costs the literal prefilter, about 2x per keystroke).
- **`diff::to_markdown` treats a commit message as untrusted text.** Header and trailer blocks
  become hard-break records, and so do lines inside a paragraph: a closing trailer run with no
  blank line above it, a line indented four columns past the message, and a `#` comment line
  (a merge's `# Conflicts:`). Body paragraphs reflow; a line that would open a block (`#`,
  `>`, `<`, a fence, a rule or setext underline, a table row, a link definition) is escaped,
  while list markers and inline markup are kept — except raw HTML, which is escaped: a
  message is not HTML, and the reader's tag stripping deleted `<sha>` and `Vec<String>`. A
  record line is shown exactly as written, smart punctuation and `^` included. No hyphen pair
  survives unescaped outside a code span or an autolink, so `--force` and `<!--` never become
  dashes. A hunk's lines are counted off by its `@@` header, never recognized by how they
  start: inside a hunk `--- x` is a removed line, and what follows the counted lines (a
  patch's `-- ` signature, the next `git format-patch` mail, prose) ends the file's fence —
  unless it still opens with a sigil, when the header counted short and the hunk goes on.
  A format-patch mail is rewritten as the `git log` record of its commit (`diff::Mail`) so
  one `emit_message` serves both. The block `git log --stat` and its relatives write under
  a message is taken off the message before it is measured, and fenced as written
  (`diff::stat_block`): every line must have a diffstat's shape, so no prose is fenced. A link reference definition in a message is found in the
  parse (`document::reference_definitions`) and its `[` escaped by `settle`: text shown
  nowhere is the one loss no reader can notice.
- **`math::parse` scans before `pulldown-latex` runs, and the scan reads what the parser
  reads.** The parser recurses per command taking the next as a bare argument (a stack
  overflow, which is an abort) and its lexer panics on a few inputs. `math::scan` keeps the
  frames the parser would have open, cutting groups with a copy of the parser's own loop and
  counting arguments from lists a test holds to the parser (`the_argument_lists_say_what_the_
  parser_reads`). A command it has no count for stays open to the end of its group; a macro
  definition is refused outright. A wide space after a letter or digit is handed to the
  parser as a plain one (`plain_spaces`), except in a text argument: the lexer steps one byte
  into it after a length. `tests/math_stack.rs` runs the parser on hostile shapes in
  a child process. Re-run both before any `pulldown-latex` bump.
- **pulldown-cmark emits no `Paragraph` inside a tight list item**, so `NodeKind::Item` is a
  leaf. The `every_byte_of_display_text_is_covered_by_a_block_or_a_separator` test catches
  mistakes here.
- **`Node::parent` is `None` for every node, deliberately.** The container pass waits for its
  real consumer (the GUI HTML emitter). Section ancestry never needed it: breadcrumb and folding
  use `Document::section_path` / `section_end`, derived per call from heading levels
  (`section_ends` is every end in one pass, for a caller that wants many: collapsing all).
  `quote_depth` is a field for the same reason.
- **Quote bars are not a prefix.** A prefix is first-row-only (list markers); a quote bar
  repeats on every row.
- **`avail` is per logical line, not per block.** `pack` takes a `LineFit` with two budgets.
  Do not hand `pack` the text or the width function — that seam keeps the packer testable.
- **`ENABLE_DEFINITION_LIST` eats `:::` directives** — a deliberate trade, recorded by a
  conformance test.
- **Every hand-rolled inline pass must check `in_code_block()`** and must assume the text run
  it wants may arrive split across two `Text` events (upstream splits at a delimiter run it then
  declines). Inline `#tags` sidestep both by running over the finished display text, block
  by block, with the kind match deciding where they may be; what that text cannot say — a
  `#` that was `\#` or `&#35;` — the parse records as it pushes (`inert_hashes`).
- **After reflow the anchor is usually mid-row.** The row containing it begins earlier at the
  new width. That is correct, not drift.
- **The gap row under a block is named by the separator byte after it**, not by a byte of its
  (empty) range. `block_at_doc` gives that byte to the next block, and `view::row_of` turns it
  into the row just above that block. `view::row_anchor` (row → anchor) and `view::row_of`
  (anchor → row) are the only conversions, and tests that need "the anchor of the top row"
  call `row_anchor` rather than reading `Row::doc.start`. That shortcut is the rule that
  resumed a reader a screen early. Guard: `view::tests::every_top_row_restores_to_itself`.
  The one bounded exception is the gap under an empty block (a `---` rule), which shares the
  block's only byte and comes back one row up.

## carrel-state (shared)

| Module | What it is |
|---|---|
| `intent.rs` | `Intent` and the small enums it needs (`Span`, `Where`, `Direction`, `SearchKey`, `NoteKey`, `Edge`). See discipline 4. |
| `state.rs`, `config.rs` | XDG state (reading positions, bookmarks, collapsed sections, the documents the desktop viewed) and XDG config. Both are injected as `Option` dirs (`None` in constructors) so tests can never reach the real files. Positions and bookmarks are saved as a `Place`: a source byte plus a signed correction (`s1024+16`), exact under the core that saved it (file unchanged) and still in the right run under another — except a diff, whose source is markdown carrel generates; a bare number is a display byte from 2026.10.21 or earlier (`Place::Legacy`). A line or mark this version cannot read is written back unchanged. Saved positions and bookmarks also keep their block by content (`Place::kept`, `s1024+16@<fnv64>.<nth><±off>`: a hand-written FNV-1a of the block's display text, which of the blocks with that text, and the offset in it), so a file edited while carrel was closed resolves them to the same text; the source place stands only when no block has that text. Resolution scans until the requested matching occurrence without allocating hash/match lists, falling back to the last surviving occurrence. A live reload carries bookmarks by block content the same way, in memory. Each state or config update takes the advisory lock on its own directory’s `.lock` before re-reading and rewriting the file. A busy lock times out after two seconds with a retryable error. A filesystem that cannot lock refuses the save. Each state update rewrites its own document’s line; bookmarks are merged three ways against what the session last saw on disk (`state::merge3`, `sync_marks_in`; `App::marks_loaded` is the baseline), so two readers on one document keep each other's — an addition on either side stays and a deletion on either side holds. A kept place another reader wrote is carried through a save as written, never re-made from this reader's parse (which may be an older text), and a reload places such a mark from the saved place rather than carrying its stand-in by content. Inside a place the neighbor hashes are joined by `^` (`…^<prev>^<next>`); a bookmarks line is comma-separated, and `mark_fields` mends lines written while the place itself held a comma. A reading position is one value and stays last-writer-wins. `config.rs` documents which keys are shared and which belong to one frontend. |
| `scan.rs`, `grep.rs`, `fuzzy.rs` | The library walk (streamed, `.gitignore`-aware via the `ignore` crate with `require_git(false)`, cached index), multi-file content search (the source is only a prefilter, `carrel_core::SourceFilter`, which never passes over a file the reader matches; a file that passes is parsed and counted by the reader's own `search`, so the home count is what opening the file finds; four workers, hits sent in entry order; inline-math views kept per file by mtime and length), and the filter's fuzzy match. |
| `tags.rs` | Tags across the folder, as a generated document (`grep::render_results`' idea again). A background thread reads every scanned entry (to 1 MiB), finds its frontmatter by the core's own rule (`carrel_core::frontmatter`) and its key lines by `meta_split` — never a YAML parse; flow lists, block lists and scalars in YAML and TOML — and its inline `#tags` by the core's own parse (`Document::tags`), run only when a byte scan cannot rule one out. `groups` nests `a/b` under `a` (a parent's count includes its children) and `render` writes a section per tag, nested tags as subsections, with a link per document, every tag and title backslash-escaped because they are untrusted text headed for a heading. |
| `links.rs`, `wiki.rs` | Forward links and backlinks with no index; `[[wikilink]]` resolution. **The link policy both readers share**: `has_scheme`, `copyable_url` (`MAX_URL`), `escapes_root`, `local_image` (which addresses name a local file), `fragment_target`, and `wiki::outside_target`; the desktop has no copies of its own. A document's worth of targets goes through one `wiki::Resolver`, which lists the folder once for the pass; nothing resolves during paint (the info card's local-link count is taken when it opens). Backlinks (`L`) run on a worker that walks and searches in one pass, the document's own folder before the rest of the folder being read in (`links::spawn_under`); the `links::Query` it returns stops the worker when dropped, since a search that finds nothing sends nothing; only regular files are opened. |
| `marginalia.rs` | Quote/context-anchored notes and highlights, atomic sidecars, Markdown export. A reader saves with `sync_in`: a three-way merge per passage against the sidecar as last seen (`Notes::loaded`), under the state lock, in which nothing either reader wrote is dropped (an edit beats a delete; two different texts for one note are merged by paragraph against the baseline, so the join happens once). |

`crates/carrel` re-exports these under the names it always used (`pub use carrel_state::{config,
…}` in `lib.rs`), so `crate::state` and `carrel::scan` still resolve.

## carrel (the TUI)

| Module | What it is |
|---|---|
| `main.rs` | Entry, `USAGE`, `key_action` (the ONE key dispatcher, called by both loops), the event loop (`run_loop`, shared by the file, piped and `--tutorial` entries), `paint` (every frame inside a DEC 2026 synchronized update plus the OSC 8 post-draw pass), mtime `Reloader`, rescan timer, signal handling, `init_terminal` and the hang-up watch. **Anything a loop must do every pass is a struct both loops tick** (`Clocks`, `BacklinkScan`, `TagScan`, `Siblings`, `Images`, `Diagrams`): the file list's loop (`run_home`) has twice lacked what the reader's had, auto-read's clock and the backlinks query. |
| `app.rs` | The state machine — `App`, `update()`, folding, bookmarks, links, `reveal_byte`, `adapt` (the single funnel every parse goes through for diff detection), `text_size`/`text_x`/`text_y`, the settings rows (`settings_rows`, derived per call, never stored), and `WELCOME` (`welcome.md`, embedded with `include_str!` and opened as a retained `Desk`). |
| `action.rs` | The terminal's `Action` (every `Intent` plus its chrome, with the exhaustive conversions) and the per-frame click-target registry (`Targets`). |
| `keys.rs` | The key-event dispatcher: vim motion set with a count register, plus the beginner bindings — which by rule only ever claim keys that were **already unbound**, so the vim set is never diminished. Its tests are the drift guards that hold `keymap.rs` to it. The one module of the state machine's neighbours that names crossterm. An unbound Ctrl chord does nothing: each map names the letters it binds with Ctrl (`stray_chord`). Alt is never bound; Alt-letter is read as Esc in the maps that type nothing (`esc_alias`, because a slow link delivers Esc-then-letter as one Alt chord) and does nothing in the maps that take text. A test walks every map against every chord. |
| `keymap.rs` | What the keys are called, as data: the help tables (key, description, and the action a click on the row runs), the footer hint tables, `accel` for menu rows, `upward`, and `MENU_KEYS`. Read by `app`, `footer` and `menu` without a dispatcher. |
| `view.rs`, `layout.rs` | Viewport (a `DocByte` anchor) and the frontend-side layout (`Layout::with_hidden`, `block_width(kind)` — exhaustive match over `NodeKind`). A block past `CHUNK_BYTES` keeps per-chunk row counts from the height pass, so paint and hit-testing wrap only the chunks on screen (`Layout::rows_window`). |
| `render.rs` | Paints rows into the `Buffer`; never uses `Paragraph`/`Wrap`. Highlights by `Buffer::set_style` over a rect, never by splitting spans. `declare_wide_cells` works around ratatui#2651. |
| `theme.rs` | The only file with a color. 17 palettes plus `omarchy` (derived from the desktop's `colors.toml`, `omarchy.rs`). |
| `home.rs` | The home screen over `carrel-state`'s scan and search: adaptive rescan while listed (2 s floor, `rescan_pause`), directory picker with path completion and remembered places, filter and content-search modes, frontmatter titles. |
| `menu.rs`, `footer.rs`, `breadcrumb.rs`, `status.rs` | Pure selectors for the right-click/`≡` menus, the lamplight hint row, the sticky heading band, and the reader's status row (the trail at its left, the chips at its right, and what each drops when the row is short). |
| `peek.rs` | The footnote peek: the whole definition (`Document::footnote_def_range`, recorded at parse), wrapped by the core's `wrap` at the box's width with the definition's own inset taken off, and its box geometry. Every row is a slice of the text, so `render::paint_peek_row` reuses the reader's text, footnote-mark and search-hit stages; links and marks inside are buttons at the box's layer. Its scroll position is a doc byte, moved by `PeekScroll` (rows): the wheel over the box, its painted `↑/↓` buttons, and the page's scroll keys. Not a pane — whatever the reader does next closes it and then happens, with two exceptions: `Enter` goes to the footnote, and **while `Peek::scrolls` says the box is drawn and the footnote longer than it**, `App::peek_key` turns the reader keymap's `Scroll`/`GoToStart`/`GoToEnd` into `PeekScroll` (clamped at both ends, never spilling onto the page). Ownership is a fact of the box's size, never of the scroll position; the footer shows `◎ footnote` with its own chips exactly then, so a chip and its key cannot disagree. A box that fits takes no scroll key. A resize closes it (it is drawn at the cell its mark was clicked at); auto-read waits while it is open. Display math and mermaid show as source in it, and a table without its rules. |
| `cli.rs` | What the command line meant where that takes judgment: `FILE:LINE` / `FILE#section` (a path that exists is never split), the nearest option or file to a mistyped one, the newest document, and a pasted or dropped path in whatever form the terminal handed it over. |
| `annotation_state.rs`, `annotation_render.rs` | Modal list/editor state for notes and highlights (terminal-free), and the terminal notes pane. |
| `stream.rs` | stdin on a thread with iterative UTF-8 carry across chunks and an eight-chunk bounded channel; keys arrive via `/dev/tty` (crossterm's native fallback). The event loop coalesces a burst for up to 16 ms, draining at most 1,024 chunks or 8 MiB plus the final chunk before returning to input, and re-parses a growing pipe no sooner than three times its last parse after it (`reparse_due`). Reading stops at `LIMITS` (64 MB or 2,000,000 lines) with a `Chunk::Stopped` the footer reports. |
| `images.rs`, `diagrams.rs`, `math_art.rs`, `plain.rs`, `ansi.rs` | Image decoding and sizing (drawn kitty/halfblock via `ratatui-image` in `render`), mermaid box art (`merman`), TeX-lite math boxes, `--plain` and `--render` output. |

Key facts:

- **Geometry is either inverted or recorded, never re-derived.** If a thing's position depends
  only on `(cols, rows, flags)`, invert the geometry function that placed it (text body,
  scrollbar thumb, home list rows). If it depends on the data drawn (footer chips, path-row
  segments, links, fold markers, pane rows), the paint pass pushes its rectangle into `Targets`
  and the event loop reads it back. `every_registered_target_covers_the_thing_it_acts_on`
  guards the registry.
- **Margins adapt to the terminal; `PAD_LEFT` is the roomy default.** Prose is centered at `max_width`;
  `App::text_x(cols, max_width)` is the real left edge and `App::text_y()` the top edge. Paint
  and hit-testing both go through them.
- **Compact geometry is derived, never persisted.** `App::side_pad`, `show_hints`,
  `band`, and `text_y` adapt reader chrome; `home::header_rows` and `visible_resume`
  govern both home painting and hit-testing. `layout::panel_size` and `wrap_ui_text`
  serve compact panes without UI dependencies. Menu scroll windows preserve their
  top row through hover; targets retain original item indices. Information-card
  scroll is separate from the document anchor. Settings windows count wrapped
  entry rows and keep the selected entry whole. Pane wheel events reuse
  `key_action` with an arrow event so keyboard and pointer routing cannot drift.
  `App::blocked_pane` shares modal feasibility between painting, action dispatch,
  and note paste; a hidden pane accepts only close/quit. Selected navigation rows
  wrap and register their complete rectangle. `layout::tail_text` elides by grapheme.
  Both event loops debounce idle resizing, but check the PTY size before input:
  a resize invalidates mouse targets and pointer gestures before dispatch. Resize
  activity also invalidates the retained terminal buffer, including shrink/grow
  bursts that end at the original dimensions.
- **Two width budgets.** `text_size` returns `(prose, bleed, height)`; `text_w()` is the prose
  measure, `bleed_w()` the full area. `table_overflows` must get the bleed width.
  `paint_rows` takes the full area and shadows a per-block rect inside the loop.
  **A block's layout width is its painted width**: `layout::block_width` gives a
  table the whole bleed (it centres by its own width) and code, math and images
  what lies right of the prose column's left edge (`measure_inset`), and
  `App::block_span_x` reads that same number back. Sizing image and math art in
  `relayout` goes through it too — never `bleed_w()` directly, or rows are wrapped
  wider than the rect that paints them and their ends are never on screen.
- **Columns-mode tables retain whole logical rows.** The frontend's `column_rows`
  bypasses wrapping; `App::table_offsets` is transient viewport state, cleared on
  document changes. `visible_row` clips at grapheme boundaries for both paint and
  pointer inversion. Search reveals its column; offsets clamp to the current width.
  Table controls register their own targets, including the block they act on.
- **Every opener ends in `relayout()`; none builds a layout of its own.** `open_path`,
  `reload_from`, `open_generated` and `open_welcome` each used to construct a plain
  `Layout::with_measure` — no math heights, cards whatever the table mode — that only a later
  resize replaced. `tests/openers.rs` guards it.
- **Hyphenation is asked, not cached.** `App::hyphenation()` is the reader's preference
  (`hyphenate`) and then `carrel_core::hyphenation_for(&doc)`, evaluated at every relayout, so
  it cannot go stale across a reload, a followed link or a growing pipe. `Layout` holds the
  answer it was built with, for the reason it holds `wrap_tables`.
- **Generated pages are retained `Desk`s:** search results, tags and the tutorial. Each
  keeps its source, notes, bookmarks and both kinds of collapsed sections in memory.
  Identical pages reuse a desk; the tutorial has one identity. A sentinel no file can be
  named lets Back/Forward return to them. Closing to the file list drops retained pages.
  `#` only *asks* (`Home::tags_wanted`): the event loop's `TagScan` reads on a thread and
  answers with `Action::HomeOpenTags`; intervening input withdraws the request.
- **A link destination is a URL on the way in, so generated pages encode their targets.**
  `links::encode_target` percent-encodes what the follower acts on (`#`, `?`, `:`, `&`, `%`,
  angle brackets, backslash, control characters); `links::resolve_local` tries the name as
  written, then percent-decoded, then without a `?query` (`links::candidates`), before the
  out-of-folder check. Search results and the
  tags page both come through it, because both are built from file names carrel did not choose.
- **One model for every place a reader can have come from.** `App::location()` captures
  the document identity and a `Place::kept` before departure. Files use their paths,
  generated pages a `\0desk/<n>` sentinel, and the pipe `(stdin)`; Home has no location.
  `history` and `future` retain these places, so Back/Forward follow unchanged paragraphs
  through edits, including while another page is open. Same-document returns resolve
  against the current parse without rereading. `push_history` caps the trail at 256 and
  empties `future`; `go_forward` pushes raw. The status row's trail is `status::trail`.
  `stash_pathless_state` keeps a pipe's notes, bookmark places and named folds separate
  from generated pages and files. `showing_pipe()` identifies the displayed document;
  `streaming` identifies the background producer; `is_live_pipe()` requires both. A
  background pipe's EOF must not stop keeping up with a watched file.
- **Bounded stream ingestion is not incremental parsing.** A displayed pipe reparses
  its accumulated text after each batch. Large finite pipes can therefore take more CPU
  than one unbounded drain; the limits provide turns for input and bound the decoded queue.
  They do not impose a fixed upper bound on Markdown parsing or layout latency.
- **Reader search recall is session-only.** `RecentSearches` retains twenty distinct
  accepted nonblank queries, at most 4,096 bytes each. Up/Down recall preserves the draft;
  editing starts a new draft. `HomeRequest` carries this opaque state from direct file,
  tutorial and pipe entry loops to interactive Home. Once a TUI has a terminal, returning
  Home does not retest piped stdin as if it were a fresh noninteractive invocation.
- **A line number means a line of the file.** `Document::line_start` maps a 1-based source
  line through the provenance table to the text it displays, and `line_of` is its inverse.
  `notes.md:42`, a `#L42` link and a search hit's line all go through `jump_to_line`, which
  goes through `reveal_byte`. (They used to scroll to visual ROW 42.)
  A byte with no source (table padding, the gap after a block) takes the line of the text
  beside it on its display row, not the next run's.
- **A `#fragment` names one place.** `Document::heading_slugs` is the one numbering, GitHub's:
  a duplicate is numbered until the result is free, so every slug is unique.
  `fragment_target` tries headings, then `<a id>`/`name` anchors written by hand (recorded
  at parse; the tags themselves are stripped); the reader also tries it percent-decoded.
- **What a reload changed is decided by content, not position** (`App::mark_changes`): a
  block is unchanged if the document as the reader last acknowledged it had one that looks
  the same — kind, heading level, fence language, list marker (a ticked task), link
  destinations and text, but no offsets — counted — so an insertion at the top marks one block, not every block
  after it, and saves in a row accumulate until `Esc`. A reload also carries collapse state
  across by name (`fold_keys` / `apply_fold_keys`: a heading's `#fragment`, a `<details>`
  by place and summary), which is also what `state.rs` persists in `folds`.
  `reload_from` also carries the viewport, search's Escape destination and selected match
  by kept place, plus bookmarks by content, before one layout. The shared path handles
  both watched files and pipe chunks. Keeping up pins the end after layout; explicit
  navigation or selection stops automatic motion, and auto-read and keeping up are exclusive.
- **Per-document facts are found once, when the document arrives** (`lay_out_new_document`
  and `find_dead_links`, which every opener reaches): task counts, footnote marks, and
  which links lead nowhere. Dead links are only ever judged inside the library — a path
  that leaves it is never probed — and never while a pipe is still arriving.
  `App::index_links` exists for the one document no opener sees: the file named on the
  command line.
- **The event loops own three more threads, one in flight each**: `TagScan` (the tags page),
  `PreviewLoad` (the head of the file list's highlighted document) and `Siblings` (a walk of
  the folder every four seconds while a document is open, resting 25× as long as a walk
  took, so a large tree is checked rarely rather than expensively). Each only ever hands `App` a
  finished answer; `update` still does no I/O.
- **`App::reveal_byte` is the one gate** for every byte-targeted jump — a fold must never make
  a destination unreachable. Hidden blocks are zero rows and zero gap; `paint_rows` must skip
  them explicitly.
- **A mouse-up belongs to the press it ends.** It reaches `update` as `SelectRelease` (copy
  the selection) only when the press began a selection — `Pointer::selecting`, kept across
  a resize. The release of a click on a button is nothing, however many words are still
  selected; treated as a selection's end, it overwrote what the button had just copied.
- **Hover lights the topmost target, and only where it shows** (`Targets::hoverable`,
  `Targets::shows`). A pane's `Absorb`, and the `PaneClose` scrim behind it, are answers —
  nothing to light — not something to look past (`Action::is_backdrop`).
- **One modal pane at a time, and `App::pane()` is the one answer to which.** Keys
  (`key_action`), paint (`render::paint_pane`), the footer, menus, the wheel and hit-testing
  all ask it, so the pane on top is the pane that owns the keys. `Pane::opened_by(Action)`
  is exhaustive: an opener of another pane *replaces* a pane that takes no typed text
  (`Pane::switches`) and is refused by one that does (help and outline filters, the search
  prompt, the folder dialog, a note draft — which nothing ever discards). While a pane is
  up, the painter lays a full-frame `PaneClose` target at `Z_SCRIM`, between the chrome and
  the pane (layers: doc 0, chrome 1, scrim 2, overlay 3, menu 4), so a click anywhere outside
  it closes it and does nothing else; the pane's own footer chips, the `≡` (which opens the
  menu in the pane's place) and the lamp sit above it. Panes never cover the status row or
  footer (`App::pane_rows`), except where one genuinely cannot show its choices above them
  (`App::pane_fits`). A menu follows the same rule by its own accessor (`App::menu_rows`:
  above the chrome when the whole menu fits there, else the frame), which paint, the
  scroll window and the resize path all ask. A key named on a pane's border is painted from the same hint tables as
  the footer, so the hint-honesty test covers it.
- **A dead terminal must end the reader quietly.** `init_terminal` replaces
  `ratatui::init`, whose panic hook and `restore()` report a failed restore with
  `eprintln!` — which panics on the very terminal that failed, and `panic = "abort"`
  made that a core dump every time a window was closed. Restores are `try_restore`,
  stderr messages go through `say!`, and `TerminalGuard::watch_for_hangup` checks
  `isatty(stdout)` every 500 ms because crossterm 0.29's `try_read` retries an EOF/`EIO`
  read forever inside `event::poll` when no SIGHUP arrives.
- **Notes go to the screen that paints them** — `App::set_note` routes between `App::note`
  and `Home::note`.
- **OSC 8 is a post-draw pass** (ratatui/crossterm have no hyperlink support); it reads the
  finished frame so overlays and theme colors are respected. `settle_links` reads the span's
  **text and style back off the cells** (one span per run of one style), so the pass prints
  only what ratatui's cells hold and has no character filter of its own to drift. A
  destination goes through `ansi::osc8_target` (shared with `--render`): `clip::line`, then
  percent-encoding to bytes 33-126. **A target is an address a terminal can open, or it is
  not sent**: a destination with a scheme as written; a relative path or a placed wikilink as
  the absolute `file:///` URI of the file it names, fragment kept (`ansi::osc8_local` over
  `App::link_files` / `App::wiki`, both filled once per document — `find_dead_links` does the
  one look at the disk, under the folder rule, via `app::local_link`); and no hyperlink for
  `#fragment`, a dead link, or a path the folder rule did not look at. `--render` applies the
  same rule in `ansi::link_targets`, with the document's own folder as the boundary — and only
  when stdout is a terminal: redirected output names no local file, since a `file://` URI is
  the reader's absolute path (`main::print_ansi`).
- **The folder rule is one type, `carrel_state::wiki::Bounds`**: a link's target is folded
  lexically and refused, with no `stat`, `read_dir` or `canonicalize` of it, when it is
  absolute or leaves the library root (the document's own folder when there is no root).
  `wiki::Resolver` asks it before step 1, so every wikilink caller is covered
  (`App::resolve_wikilinks`, `forward_rows`, `links::links_to_within`, `--render`);
  `app::local_link` is the same rule for markdown links. The resolver records what it
  touches under `cfg(test)`, and the test asserts it touches nothing for an escaping target.
- **Hidden text has one rule, `carrel_core::hidden`**: tag characters (U+E0000–E007F) and
  the interlinear annotation controls (U+FFF9–FFFB) are removed; the three real subdivision
  flags (England, Scotland, Wales) are kept whole. **They never enter `Document::text`** —
  the parser's one text funnel (`Builder::push`) leaves them out, each shown stretch keeping
  its own source bytes — so search, selection, copy, widths and printing read what the
  reader is shown by construction, and the home search's `SourceFilter` agrees (its gap
  already covers non-ASCII between two shown characters; the property test's fragments
  include them). `strip` is asked again at every exit — the screen (`render::scrub_cells`,
  a pass over the finished buffer before `settle_links`), the clipboard (`clip`), printed
  output (`plain::push_text`) — for the text that is not a document's: names, titles, paths. Bidi
  controls are a different matter and stay as they were: gone from the screen (ratatui drops
  zero-width clusters) and the clipboard, kept in printed body text, escaped in names.
- **A cluster measures what the cells hold** (`carrel_core::cluster_width`): zero for a control
  character (tab and line break excepted), the soft hyphen, and any cluster of no width (a
  lone zero-width space or joiner, a bidi control, a BOM, a stray combining mark), all of
  which `Buffer::set_stringn` drops; and one extra cell per halfwidth voiced mark
  (U+FF9E/FF9F), which it widens. A minimum of one cell put every later column on the row
  one off from its paint. Guard: `tests/measure.rs::a_cluster_the_frame_does_not_show_takes_no_column`.
- **Never call `ratatui_image::Picker::from_query_stdio`** — its query thread steals stdin.
  Font size comes from `TIOCGWINSZ`, protocol from the environment. Pixels never enter the core.
- **The lightbox is modal.** `App::lightbox` names an image block without moving
  the document anchor; the existing image pipeline renders it fitted to the full
  viewport. It owns keyboard and pointer input, including tiny windows. Closing
  exposes the same reader position. No terminal query and no remote fetching.
- **Marginalia never modifies the source.** `marginalia` stores doc-byte ranges,
  quotes and context in per-document state sidecars; ambiguous/missing quotes stay
  unresolved. Failed reads block writes; failed saves retain drafts. Pane state and
  note traversal indices live separately from viewport coordinates. Piped notes
  and generated-page notes are retained across link round trips, in memory only.
- **Paste is text, never a command stream.** Bracketed paste stays enabled throughout
  the TUI and is disabled on teardown. `paste_input` routes to the visible note editor,
  home input/path opener, or reader search/help/outline; hidden panes and normal reading
  accept none. Single-line inputs take the first nonblank line, turn tabs into spaces,
  drop controls and cap each paste at 256 scalars without splitting a grapheme. Matching
  runs once per paste. Backspace removes one grapheme in every text input; Ctrl-W
  (`SearchKey::DeleteWord`, `NoteKey::DeleteWord`) removes readline's word over whole
  graphemes, with `/` a boundary too in the folder picker, and Ctrl-U (`SearchKey::Clear`,
  `NoteKey::DeleteToLineStart`) the input, or a note's line up to the cursor. In a note
  Ctrl-W, Ctrl-U, Home and End keep to the cursor's line; Ctrl-W at a line's start erases
  the break alone. All three
  go through `app::erase_input`, so each input's after-erase work (re-search, refilter,
  grep restart) runs once for any of them; neither chord climbs an empty picker.
- **Commit-message hyphens follow the Markdown parser's inline boundaries.** The diff
  adapter parses each message run with the shared `document::markdown_options`, minus
  math and smart punctuation, and protects code spans and autolinks by source offsets
  before escaping dollar signs and hyphen pairs elsewhere. A numbered line such as `2)`
  can continue a paragraph; a hand-written list-marker split cannot identify code spans.
- **Sub-image scroll clipping is deferred** (top-anchored crop) until the GUI's image work.
- **Carrel never reports success it cannot verify.** OSC 52 is written blind — there is no
  reply — so the clipboard notes say what was sent, and the mechanism is documented in the
  help sheet and the man page's CLIPBOARD section instead of being asserted. The image
  protocol is likewise never probed (`from_query_stdio` hangs), so `Images::kind()` reports
  what `from_fontsize` actually chose and the info card prints it rather than the README's
  claim. Anything added here that cannot be checked must say so.
- **A mermaid block is bounded before it is drawn** (`diagrams.rs`, the table in its module
  doc). `merman`'s cost is not a function of source size — a 49 KB sequence diagram wanted
  more than 4 GB and the failed allocation aborted the process; a 20 KB flowchart fan laid out
  for over a minute; 14 KB of `a & b & … --> c & d & …` parsed to a million edges — and a
  thread cannot be stopped, so every limit is decided before the step it protects: source
  bytes (comment lines aside), `&` fan-out and `{ }` depth off the text; items and nesting
  off the parse (`merman`'s own resource policy, set explicitly); a flowchart's nodes,
  nodes × edges and squared degrees (`FlowCost` — its layout time follows the tallest rank,
  which the model cannot give, so these bound it from above); a class or ER diagram's
  nodes² × edges (`MAX_RELATION_WORK` — a different layout, costly on tangled relations and
  not bounded by the item count: 300 classes with 1,600 relations were 4–6.5 s); the sequence grid by
  `sequence_cells` (its renderer budgets nothing); then the art's cells. **Each limit is a
  bound on cost, set from the measurements in the module doc with headroom over ordinary
  diagrams; none bounds width or height**, and `ordinary_diagrams_are_drawn_whatever_their_width`
  holds the corpus that must keep drawing. Per document: source requested, art cells kept,
  seconds of rendering. A block a limit kept as source is reported (`diagrams::Refused` →
  `App::diagram_refused`) and says so on its gap row, beside the copy chip; a block that is
  merely not drawable says nothing.
  **The values were measured against 0.8.0-alpha.5; re-measure on a bump.**
  `Diagrams::sync` in `main.rs` drops the receiver when the document closes, which is what
  stops the worker and what makes a reopened file ask again.
- **Selection is a doc-byte range**; `cluster_at_col` in core is the pointer-hit inverse of
  `cols_for_doc_range`. Copy goes out via OSC 52.

## carrel-gtk (the desktop reader)

`main.rs` is the window and its wiring: one `Reader` per window, which owns the page, the
history and which of the two pages (home, reader) shows. `reading.rs` is pure (page HTML, what a link
click does through `carrel-state`'s shared link policy, byte↔UTF-16 conversion, status
wording) and holds the tests; `controller.js` runs in an
isolated world named `carrel` and is the only script; `reader.css` styles the core's HTML.

The rest of the window:

| Module | What it holds |
|---|---|
| `library.rs` | Pure: a walked folder as a tree (`Library`, `Row`), the filter, the overview numbers, what was viewed, and the home page's wording. |
| `room.rs` | The folder being read in: walks it on a worker, walks again while the window is active, and hands the result to `desk.rs` and `tree.rs`. |
| `desk.rs`, `tree.rs` | The home page, and the drawer's folder list. |
| `split.rs`, `fold.rs`, `stage.rs` | Widgets that move: the drawer beside the page, a row at part of its height, and the overlay that draws one page becoming another. |
| `motion.rs` | The one spring they all use. Interruptible; no tick callback while nothing moves; jumps when the desktop wants no animations. |
| `print.rs`, `look.rs`, `window.css` | The printed buttons, lamp, ribbon and book spines; the inks, day and night; the stylesheet. |
| `appfonts/` | A crate of its own for the one `unsafe` call (fontconfig), so the reader keeps `unsafe_code = "forbid"`. |

- **Transitions are pictures.** `stage.rs` snapshots a widget once and moves the picture, so
  no page is laid out during a transition. A picture needs a ground of its own (`.floor` in
  `window.css`), or what is behind it shows through. The stage covers the web view until
  the page says it is drawn (`carrel.painted`), because WebKit paints blank frames while it
  loads. This holds with animations off too. It gives up after
  2.5 seconds.
- **The drawer sizes the page once, then slides.** Laying text out at every frame is what
  makes a sidebar stutter.
- **GTK gives `:focus-visible` to every ancestor of the focused widget.** Ask for
  `:focus:focus-visible`, or whole panels get a ring.
- **A `FlowBox` with nothing focusable in it swallows Tab for good.** Set `can_focus` to
  false on it.
- **The build stays on the GTK 4.10 API.** A newer property is looked up by name and used
  when it is there (`tab-behavior` in `tree.rs`).
- **The segment table is the contract.** `carrel-core::html::page` emits one DOM text node
  per doc-byte range; the controller checks the page against it on `ready()` and refuses
  find, outline and links if they differ. `ready()` calls `document.body.normalize()` first:
  WebKit splits a very long text node into several, and without it a 200,000-character
  paragraph fails the check (break-checked).
- **Only the app's own load is allowed.** `decide_policy` lets through one navigation of
  type Other, with no gesture, to the URI in `State.expect`, taken once; every other
  navigation is refused, and `#carrel-link-N` fragments become link actions.
- **The window holds the `Rc<Reader>`** through its close handler. With only weak references
  the reader dropped while the page loaded and no callback fired: a blank window.
- **Position reports are ignored until the page has passed its check**, or a report from the
  half-built page reads as "the top" and deletes the saved place.
- **Dark mode is a class, not a media query**: `look::is_lit` is the one answer for the
  windows and the page, which gets `<html class="dark">`. It starts from the desktop's
  preference and is saved as `gtk.lamp` once the reader turns the lamp.

## Pinned dependencies — bump with care

| Crate | Pin | Why |
|---|---|---|
| `unicode-width` | `=0.2.2` | A bump silently changes reflow. Measure the **cluster string**, never sum per-char widths. Helix pins `=0.1.12` for the opposite reason. |
| `merman`, `merman-core`, `merman-ascii` | `=0.8.0-alpha.5`, all three | Alpha line breaks API between alphas; merman's own sibling deps are caret ranges, so an unlocked `cargo install` drifted to alpha.6 and failed (2026-09-02). `ascii` feature only — `png` costs +12 MiB. Bump all three together after a scratch-crate fidelity check. |
| `pulldown-latex` | `=0.8.0` | Same rule as `unicode-width`. |
| `ratatui-image` | default features **off** | Defaults drag in libchafa + pkg-config. |
| `image` | codecs listed explicitly | The default set enables every format; this project counts binary bytes. |
| `regex` | — | The biggest binary cost (+1.59 MiB), which is what makes syntect's `regex-fancy` free. |

Binary is ~10.5 MiB release; merman's ascii tier is +6.8 MiB of that (an accepted cost).

## Security posture

A markdown file is untrusted input. Carrel fetches nothing, spawns nothing, follows no
symlinks during the walk, reads no ignore file above the root, canonicalizes link targets and
asks for a second Enter before opening one outside the library, strips control characters
from URLs before OSC 8, and honors `NO_COLOR`. The desktop reader runs no document
script (JavaScript markup is off and the CSP is `default-src 'none'`), loads images only
from inside the folder being read, and copies URLs rather than opening them. The index cache holds paths and mtimes only.
