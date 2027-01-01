# Architecture

Carrel is a markdown **reader** (not an editor), written in Blood, with two readers on shared
packages: one in the terminal and one in a GTK4 window.

```
blood/core/        document model · search · layout primitives.  NO UI, NO EFFECTS, EVER.
blood/state/       what every reader shares above the model: the intents a reader can ask
                   for, persistence, file discovery.  No UI, no terminal geometry in its API.
blood/carrel/      the terminal reader; blood/term/ is the terminal itself, and
                   blood/program/ the `main` that is built into `carrel`.
blood/carrel_gtk/  the GTK4 + WebKitGTK desktop reader, not yet packaged; blood/gtk/ binds it,
                   and blood/page/ is its side of the page, a library WebKit loads.
blood/{cmark,latex,diagrams,grammars,hyphen,images}/
                   what the Rust version took from other people's crates, ported.
```

They are one workspace with one version (`blood/VERSION`) and are built and released together.
Until 2026.12.26 Carrel was written in Rust; the tag `rust-final` has that tree.
`blood/PORTING.md` says where the two differ on purpose and what is peculiar to Blood, and has
the measurements that the times in this file come from (one x86-64 machine).

The full spec (position types, data structures, algorithms, the resize path, a 20-item
"do not do this" list keyed to failures in real editors) is `docs/architecture.md` in the private
notes repo, checked out at `../carrel-notes` on the maintainer's machine. Read it before
touching `blood/core`. Design specs and plans for each feature slate live there too, under
`docs/superpowers/{specs,plans}/`.

## The rule that outranks everything

> There is exactly one authoritative coordinate space: a byte offset into a flattened,
> unwrapped display text (`Document.text`). Screen row, wrap column, and highlight rectangle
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

1. **No sized layout type in `carrel_core`'s public API.** `fn height() -> u16` is the shape
   that killed Helix's view layer. `Node.indent: u16` is fine — it is width-*independent*.
2. **Positions are byte offsets.** Never line numbers, never pixels. Scroll position is a
   `DocByte` anchor; the row is a derived cache.
3. **The core emits semantic scopes and tokens, never ANSI and never RGBA.** Each frontend maps.
4. **Share the intents, bind keys and pointer per frontend.** The shared vocabulary is
   `carrel_state.Intent`: everything a reader can ask for, addressed by the document
   (a doc byte, a block, a heading, a link, an index into a list the document or library
   defines). The terminal's `Action` is every intent plus its own chrome — anything carrying
   a cell, a visual row or a row count, or driving a surface only the terminal draws (its
   menus, the scrim, the hint row, the key sheet, the settings rows, the palettes, the
   measure in cells). `Action.Do(Intent)` is the first kind and every other case the second,
   so a new action is one or the other from the start.
5. **Never let the TUI dictate a core type.**
6. **The TUI's state machine is terminal-free.** `action`, `app`, `layout`, `view`, `home`,
   `keymap`, `menu`, `footer`, `breadcrumb`, `status`, `peek`, `cli`, `plain`, `ansi`,
   `images`, `diagrams`, `math_art` and `annotation_state` never name `term`, and the one
   effect they may need is `carrel_state.Disk`, so behavior is tested with no terminal.
   They are still shaped by it (`App` is sized in cells), which is why they are not in
   `state`: a package boundary blocks dependencies, not shapes. What the keys are called is
   data in `keymap.blood`; `keys.blood` reads a key press.
7. **`state` is UI-free and geometry-free.** No UI or frontend dependency, no ANSI, no
   cell pair, rectangle or `u16` named for a cell, and no `u16` at all in the intents. The one
   exemption is a terminal config key stored in the shared file in the terminal's unit, and
   it is marked where it is (`// discipline: terminal key`).

`blood run -- check-discipline` enforces 1–4, 6 and 7. It looks for names, with comments and
strings taken out, which in Blood is enough: there are no imports, so whatever is used is
written in full. Rule 6 follows every name on to the files behind it, so a listed file that
reaches `term` through three others is caught too. The compiler does the rest: `core` has
`caps: []`, so it cannot read a file or a clock, and an effect anywhere shows as `needs` in
the signature of everything above it. No package may be built with `generate`,
`program_tests` or the tasks in `scripts/`. `blood run -- break-checks` breaks each rule in a
copy and sees it reported. Color (rule 3's RGBA half) is a convention, not a check.

## Decisions already made — do not relitigate

Each was researched at length; the reasoning and runner-up are recorded in the private notes
(`idea.md`, `architecture.md`, `NAMING.md`). Open an issue with new evidence before a PR that
reopens one.

| Decision | Outcome |
|---|---|
| Language | **Blood**, since the release after 2026.12.26. Rust before; `blood/PORTING.md` has how it was brought over |
| Parser | **`blood/cmark`**, a port of pulldown-cmark 0.13.6, for per-event byte offsets *including inlines*. comrak gives line/column only and was reversed out |
| Architecture | **One core package + independent frontends**, seam **below** layout |
| GUI toolkit | **GTK4 shell + WebKitGTK 6 content view** (`blood/gtk`, our own bindings), floor WebKitGTK 2.44 |
| Sequencing | **Terminal first**. The desktop preview opens local files using the shared model |
| Scrollbar vs O(1) resize | **Keep the scrollbar.** Eager O(N) height pass behind a 40 ms debounce: on 1 MB of mixed Markdown a resize takes 8 ms. Before input is acted on the window's size is asked for, debounce or not. The estimate-then-refine fallback stays unwritten |
| Highlighting | **syntect's rules and grammars**, not tree-sitter, whose grammars cost 37.9 ms to load *per language* when this was decided and syntect's 0.8 ms for all. Ported in `blood/grammars`, with fancy-regex to run them |
| Text storage | **One `str`. No rope**, and no index of lines — the document is read-only |
| Windows | **Declined** (nobody here can field-test a Windows terminal). Six unix targets are the full set |
| Remote URLs / fetching | **Never.** No HTTP client, no TLS library: `blood/package.lock` lists what is not ours, and no `package.blood` asks for the network. Clicking a URL copies it; carrel never opens a browser |
| GUI search mapping | Settled: the core search API is frozen as byte ranges, which is exactly what a DOM-range mapping needs (segment table from the core's HTML emitter, CSS Custom Highlight API) |
| Row cache | **None, on purpose.** Painting a whole frame again, wrapping included, takes 0.12 ms. Do not add one without a measurement that demands it |

## core

| Module | What it is |
|---|---|
| `position.blood` | `SrcByte` / `DocByte` / `NodeId` / `BlockIdx` / `Affinity`, and `Span`, a range of the text. Every position is a u32 byte offset by design. Blood's integer conversions wrap without a word, so clamp before narrowing. |
| `document*.blood` | The display-text model with the **doc-to-source provenance table** (`Prov`) — the part no editor has, because editors have source space == doc space and a markdown reader does not. `document.blood` is the type, a value of plain fields with nothing cached in it; `document_build` goes over the parser's events, `document_push` puts text in, and one file each has tables and the frontmatter card (`document_align`), HTML, links, tags, tabs, scripts, the outline and places. Paragraphs, headings, code, lists, quotes, tables, rules, inline style, frontmatter metadata cards, definition lists, footnotes, GFM alerts, `<details>`, wikilinks, `www.` and bare `http(s)://` autolinks (the URL taken from the source where smart punctuation rewrote the text; one cut short by markup stays text), attached `^sup^`/`~sub~`, inline `#tags` (`Document.tags`: doc ranges found after the parse over the whole display text, so a split run cannot cut one; the text is untouched). The match over the parser's events has **no catch-all**: a kind added to `cmark` fails to compile here rather than silently dropping a construct. |
| `search.blood` | Complete per spec, on Blood's `regex`. `Matches` holds no row/column/width/block. `Matches.intersecting` implements the wrap-affinity rule as two half-open comparisons. `content_pattern` keeps grep (home-screen `/`) and reader matching identical. A letter typed into a search of 1 MB takes 0.3 ms. |
| `source_filter.blood`, `source_loose.blood` | `SourceFilter.may_match`: could the reader find this needle in this file, answered from the source without building a document. A superset test — `false` only when the reader's `search` finds nothing in `Document.parse(src)` — in two passes: the needle's characters in order over the source (each also as any entity, with a gap between any two that absorbs every construct the parser hides: markup, tags, comments, link destinations, reference labels and definitions, wikilink targets, task boxes, list numbers, fence info strings, dropped table cells); and the same over `math_view(src)`, the source with each inline math span replaced by its rendering, for a file that can hold inline math. `math_view` depends on the source alone, so a caller keeps it per file. The matcher is a machine of its own (`Loose`), held by a test to the regular expression it stands for: new hidden text goes in both. A property test cuts needles out of parsed display text and asserts the filter passes the source. |
| `layout_*.blood` | The reflow layer. `layout_units` = all Unicode (UAX #14 break units, measured, width-independent); `layout_pack` = all fitting (never sees a string, so its invariants are testable against hand-built units); `layout_wrap` = one slice of text into rows; `layout_width` = what a cluster measures, and columns to bytes and back; `layout_blocks` = the entry points and the 64 KiB chunker. **Everything wraps through `wrap_slice`** — what differs is the fit: code carries a continuation marker + hanging indent, tables arrive pre-aligned from parse, images/mermaid/math wrap their alt text while their real heights are a frontend's (`overrides` of `Layout.build`). `layout_property_tests.blood` holds the property tests. |
| `blood/hyphen` | Where a word may be divided, and whether this document's words should be. Liang's algorithm over ten of TeX's hyph-utf8 pattern sets — en-us, de-1996, fr, es, it, pt, nl, da, nb (for `no`/`nb`/`nn`), pl — each embedded unmodified with its license header (all-permissive, MIT, or BSD-3; LPPL-only sets such as Swedish and Russian are deliberately absent; `THIRD-PARTY-NOTICES` collects them), each built when first asked for (`Hyphenators`, which the program owns and lends). The Rust version agreed with an independent implementation (Typst's `hypher`) over 61k Wikipedia words but for the exception lists, and golden tests hold this one to its answers. `Hyphenator.word_in` is the narrow rule for what divides at all (a free-standing lowercase word of six letters or more in the language's own alphabet; German alone may open with a capital; French and Italian keep elision because their patterns score the apostrophe); `Document.hyphenation` decides per document — a `lang:`/`language:` in the frontmatter (BCP 47 primary subtag; one without patterns, or `de-1901`, is `Off`, never English), else `Document.reads_as_english` (function-word share of the first 2,000 prose words, inline code excluded: English measured 10–18%, thirteen other languages ≤ 0.2%, threshold one word in sixteen — and almost no word with a non-ASCII letter, which is what catches a German note quoting English). Only English is ever inferred. Everything fails toward *not dividing*. |
| `highlight.blood`, `tokens.blood` | The scopes of `blood/grammars` classified into semantic `TokenKind`s (including `Inserted`/`Deleted`/`Meta` for diffs). **Lazy** — `Tokens` keeps each block's from its first paint, and a new document takes a new `Tokens`. Two passes (`container` before `specific`, the innermost scope that says anything). A scope is matched by whole parts (`within`): `stringy` is not `string`. A block past 32 KiB (`MAX_HIGHLIGHT_BYTES`) stays plain, since its first paint would wait for it. |
| `hidden.blood` | The characters that are drawn as nothing and can carry text nobody sees: tag characters (U+E0000–E007F) and the interlinear annotation controls (U+FFF9–FFFB). The parser leaves them out of `Document.text`; `strip` is asked wherever other text leaves (cells, clipboard, printed names). Only the three subdivision flags are kept. Bidi controls, joiners, variation selectors and the soft hyphen are deliberately not here. |
| `html.blood` | `page`: the document as HTML for the desktop reader, with one DOM text node per doc-byte range and the table that says which. |
| `blood/latex` | LaTeX to a cell-free `MathExpr`. Inline math enters `Document.text` already rendered — the display text is authoritative. |
| `diff*.blood` | Turns a unified diff or `git log -p` into markdown — a heading per commit and per file, hunks as `diff` fences — so folding, breadcrumb, outline and search work on diffs with no new code. Detection never touches a `.md` file. |

Word-level diff emphasis lives in `diff_words.blood` (`emphasize`): a bounded LCS over
Unicode word boundaries within adjacent removal/addition runs splits the line tokens
into semantic `InsertedWord` / `DeletedWord` ranges. It never rewrites display text.

Key facts that are easy to get wrong:

- **A hyphen is a fact about a row, never a character in the text.** `wrap_with` sets `Row.hyphen`
  on a row that ends inside a divided word and reserves one cell for the mark; the frontend draws
  it. A divided row is the one break with **no gap**: its `doc.end` is the next row's `doc.start`.
  The packer still never sees a string — it asks a `divide` closure for a head that fits and
  decides the geometry itself (the hole must be at least `max(4, avail / 8)` cells, never a line's
  last word, never a third row running — the author's soft hyphens count toward that and are never
  refused for it). Only rows narrower than `NARROW_BELOW` (70) are considered, judged per logical
  line, so a nested list item in a wide window qualifies. Plain `wrap` never divides by a
  language's patterns.
- **A run wider than the whole row is cut by the packer, on the packer's terms.** `pack` asks a
  `split` closure only for a unit that misses an EMPTY row, and again for its tail until what is
  left fits; an answer whose head does not fit with its mark, or makes no progress, is not
  believed and the unit is placed whole (a lone wide cluster overhangs, as ever). The closure
  (`split` in `layout_units.blood`) divides a word of the document's language at its latest
  pattern point (`hyphen: true`), else cuts at a cluster boundary and reserves a cell for a
  continuation mark (`Row.split`, painted `↩`, dim) — except on a code line, whose next row
  already carries `↳`, and on a one-cell row, which has no cell to give. Like the hyphen, the mark
  is in no text and the cut leaves no gap.
- **Output that leaves the screen lays out under a `Division`** (`wrap_divided`). The screen is
  `Division.Fill` — everything above. `--plain` (and `--render` under `NO_COLOR`) is
  `Division.Never`, `fmt`'s rule: `whole_words` joins units across the author's soft
  hyphens so a soft-hyphenated word packs whole, no word is divided to fill a row, and `split`
  answers `None`, so a run wider than an empty row is placed whole on a row of its own and
  overhangs — no row is ever marked, and nothing is added. Styled `--render` is
  `Division.Overwide`: the same line breaks, except that a run wider than the whole row is cut
  as the screen cuts it (`split_whole`: its latest soft hyphen that fits with the hyphen,
  else `split`), and the frontend writes the mark faint. Neither linear mode cuts a code line —
  its mark is the next row's `↳`, in cells linear output prints as the code's indentation.
- **Table alignment happens at parse, not at paint.** Column widths are max-content display
  widths (width-independent), cells pad with synthetic spaces in the display text, every visual
  row is one contiguous doc range. The `│` separators are paint-time decoration. The synthetic
  `\t` between cells marks a cell boundary; the card view finds cells through `Table.cell_starts`.
- **The frontmatter card is aligned at parse too.** The blanks after each key's separator are
  padded so every value starts in ONE column (`value_col`: the widest key + gap + separator, the
  key capped at 16 cells, plus a space), and the reflow layer hangs a wrapped value under that
  column — or, too narrow for one, stacks the key over its value. The card's rows are ordinary
  rows, painted as any other; only the `╭ │ ╰` rule is decoration (`╶` for a one-row card).
  `meta_split` is the one "which lines are keys" predicate that parse, layout, paint, the
  hyphenation language check and the frontend's tag and title scans share, and it takes the
  block's `MetaFormat`: YAML splits at `:`, TOML at `=`, never at the other's. Alignment is
  decided per line, so a CRLF file — whose `\r`s the parser drops — still aligns, with exact
  provenance. The body is shown **raw** — no sub/superscript, entities or smart punctuation — so
  its text differs from its source only by that padding and expanded tabs, each a run of its own;
  `Document.copy_text` gives both back.
- **Whether a file HAS frontmatter is `carrel_core.document.frontmatter(src)`**, by which the
  builder too takes its frontmatter: only at the very start (after a BOM), parsing nothing past
  the closing fence. The tag scan, the home list's titles and anything else reading
  frontmatter without a `Document` go through it (`carrel_state.title.read_front` for a file's
  head), so a scan cannot index a block the reader shows as a rule.
- **Tabs are expanded at parse, not at layout** — a tab's width depends on its column, which a
  width function that sees one cluster at a time cannot express.
- **A parser's text event is not always a source substring** (entity decoding, smart punctuation
  change byte lengths). This is why `Prov` exists; `doc = src - block_start` is false. Search
  bridges smart punctuation in the PATTERN, never the text: `fold_punctuation` widens `'` `"`
  `...` `--` `---` (and their typographic forms) into classes holding both spellings. The home
  grep's SOURCE filter is `SourceFilter`, which also passes a file whose display spells the needle
  through an entity, across markup or block structure, or in rendered inline math. The grep then
  counts by parsing the file and running the reader's own `search` — a hyphen run becomes however
  many dashes the parser decides (`---` is `—`, holding no `--`) except in code, which no source
  pattern can tell apart. A lone `-` is not widened — the parser never makes a dash from one. A
  text holding a soft hyphen (U+00AD) gets `content_pattern_soft`, which allows one between any
  two needle characters; only such a text pays for it.
- **`to_markdown` treats a commit message as untrusted text.** Header and trailer blocks become
  hard-break records, and so do lines inside a paragraph: a closing trailer run with no blank line
  above it, a line indented four columns past the message, and a `#` comment line (a merge's `#
  Conflicts:`). Body paragraphs reflow; a line that would open a block (`#`, `>`, `<`, a fence, a
  rule or setext underline, a table row, a link definition) is escaped, while list markers and
  inline markup are kept — except raw HTML, which is escaped: a message is not HTML, and the
  reader's tag stripping deleted `<sha>` and `Vec<String>`. A record line is shown exactly as
  written, smart punctuation and `^` included. No hyphen pair survives unescaped outside a code
  span or an autolink, so `--force` and `<!--` never become dashes. A hunk's lines are counted off
  by its `@@` header, never recognized by how they start: inside a hunk `--- x` is a removed line,
  and what follows the counted lines (a patch's `-- ` signature, the next `git format-patch` mail,
  prose) ends the file's fence — unless it still opens with a sigil, when the header counted short
  and the hunk goes on. A format-patch mail is rewritten as the `git log` record of its commit
  (`Mail`) so one `emit_message` serves both. The block `git log --stat` and its relatives write
  under a message is taken off the message before it is measured, and fenced as written
  (`stat_block`): every line must have a diffstat's shape, so no prose is fenced. A link reference
  definition in a message is found in the parse (`carrel_core.document.reference_definitions`) and
  its `[` escaped by `settle`: text shown nowhere is the one loss no reader can notice.
- **`latex.parse` scans before its parser runs.** The scan (`scan.blood`) was written to keep
  pulldown-latex from overflowing the stack and from panicking. The port does neither, but what
  the scan refuses is shown as source, which is part of the text, so the rule stays: groups past
  `MAX_DEPTH` (256), commands waiting for an argument past `MAX_BARE_CHAIN` (64), and any macro
  definition. It counts arguments from lists that a test holds to the parser ("the argument
  lists say what the parser reads"); a command it has no count for stays open to the end of its
  group. A wide space after a letter or digit is handed on as a plain one (`plain_spaces`),
  except in a text argument. `blood/latex/src/stack_tests.blood` holds the parser on hostile
  shapes.
- **`cmark` emits no paragraph inside a tight list item**, so `NodeKind.Item` is a leaf. The
  test "every byte of the text is in a block or between two" catches mistakes here.
- **A `Node` does not know its parent, deliberately.** Nothing has needed the containers. Section
  ancestry never did: breadcrumb and folding use `Document.section_path` / `section_end`, derived
  per call from heading levels (`section_ends` is every end in one pass, for a caller that wants
  many: collapsing all). `quote_depth` is a field for the same reason.
- **Quote bars are not a prefix.** A prefix is first-row-only (list markers); a quote bar
  repeats on every row.
- **`avail` is per logical line, not per block.** `pack` takes a `LineFit` with two budgets.
  Do not hand `pack` the text or the width function — that seam keeps the packer testable.
- **Definition lists eat `:::` directives** — a deliberate trade, recorded by the test "directive
  blocks are eaten by the definition list extension".
- **An inline pass of our own must leave code alone**, and must not assume that a run of text
  comes in one event: the parser splits it at a delimiter it then declines, and `run_events`
  joins what stands together in the source. Inline `#tags` sidestep both by running over the
  finished display text, block by block, with the kind match deciding where they may be; what
  that text cannot say — a `#` that was `\#` or `&#35;` — the parse records as it pushes
  (`mark_inert_hashes`).
- **After reflow the anchor is usually mid-row.** The row containing it begins earlier at the
  new width. That is correct, not drift.
- **The gap row under a block is named by the separator byte after it**, not by a byte of its
  (empty) range. `block_at_doc` gives that byte to the next block, and `view.row_of` turns it into
  the row just above that block. `view.row_anchor` (row → anchor) and `view.row_of` (anchor → row)
  are the only conversions, and tests that need "the anchor of the top row" call `row_anchor`
  rather than reading `Row.doc.start`: that shortcut once resumed a reader a screen early. Guard:
  "every top row restores to itself". The one bounded exception is the gap under an empty block (a
  `---` rule), which shares the block's only byte and comes back one row up.

## state (shared)

| Module | What it is |
|---|---|
| `intent.blood` | `Intent` and the small enums it needs (`Span`, `Where`, `Direction`, `SearchKey`, `NoteKey`, `Edge`). See discipline 4. |
| `state.blood`, `place.blood`, `config.blood`, `store.blood` | XDG state (reading positions, bookmarks, collapsed sections, the documents the desktop viewed) and XDG config. Every function is told the folder, and an `App` is made without one, so tests can never reach the real files. Positions and bookmarks are saved as a `Place`: a source byte plus a signed correction (`s1024+16`), exact under the core that saved it (file unchanged) and still in the right run under another — except a diff, whose source is markdown carrel generates; a bare number is a display byte from 2026.10.21 or earlier (`Place.Legacy`). A line or mark this version cannot read is written back unchanged. A place also keeps its block by content (`Place.kept`, `s1024+16@<hash>.<nth><±off>^<prev>^<next>`: an FNV-1a of the block's display text, which of the blocks with that text, the offset in it, and the hashes of its neighbors), so a file edited while carrel was closed resolves it to the same text. Of blocks with the same text, `pick` takes the one whose neighbors are most alike, then the one nearest in count; the source place stands only when none is found. A live reload carries bookmarks by block content the same way, in memory. Each state or config update takes the advisory lock on its own folder's `.lock` (`hold`) before re-reading and rewriting the file. A busy lock times out after two seconds with a retryable error. A filesystem that cannot lock refuses the save. Each state update rewrites its own document's line; bookmarks are merged three ways against what the session last saw on disk (`merge3`, `sync_marks_in`; `App.marks_loaded` is the baseline), so two readers on one document keep each other's — an addition on either side stays and a deletion on either side holds. A kept place another reader wrote is carried through a save as written, never re-made from this reader's parse (which may be an older text), and a reload places such a mark from the saved place rather than carrying its stand-in by content. A bookmarks line is comma-separated, and `mark_fields` mends lines written while the place itself held a comma. A reading position is one value and stays last-writer-wins. `config.blood` documents which keys are shared and which belong to one frontend. |
| `scan.blood`, `ignore.blood`, `grep.blood`, `fuzzy.blood` | The library walk (streamed, cached index; `.gitignore` is honored outside a git repository too, and no ignore file above the root, nor git's global one, is read), multi-file content search (the source is only a prefilter, `carrel_core.SourceFilter`, which never passes over a file the reader matches; a file that passes is parsed and counted by the reader's own `search`, so the home count is what opening the file finds; four workers, hits sent in entry order; inline-math views kept per file by mtime and length in `Views`, which the program owns), and the filter's fuzzy match. |
| `job.blood`, `crew.blood` | Work on a thread. Blood joins every thread, so work nobody wants is let go in two steps: `Job.leave` sets a flag that the worker looks at before each file and returns at once, and `Job.end` waits. `in_order` shares files among workers and hands on their answers in the files' order. |
| `tags.blood`, `tag_page.blood` | Tags across the folder, as a generated document (`grep.render_results`' idea again). A background thread, with up to eight workers, reads every scanned entry (to 1 MiB), finds its frontmatter by the core's own rule and its key lines by `meta_split` — never a YAML parse; flow lists, block lists and scalars in YAML and TOML — and its inline `#tags` by the core's own parse (`Document.tags`), run only when a byte scan cannot rule one out. `groups` nests `a/b` under `a` (a parent's count includes its children) and `render` writes a section per tag, nested tags as subsections, with a link per document, every tag and title backslash-escaped because they are untrusted text headed for a heading. |
| `links.blood`, `backlinks.blood`, `wiki.blood` | Forward links and backlinks with no index; `[[wikilink]]` resolution. **The link policy both readers share**: `has_scheme`, `copyable_url` (`MAX_URL`), `escapes_root`, `local_image` (which addresses name a local file), `fragment_target`, and `wiki.outside_target`; the desktop has no copies of its own. A document's worth of targets goes through one `wiki.Resolver`, which lists the folder once for the pass; nothing resolves during paint (the info card's local-link count is taken when it opens). Backlinks (`L`) run on a worker that walks and searches in one pass, the document's own folder before the rest of the folder being read in (`links.spawn_under`, a `Job`); only regular files are opened. |
| `marginalia.blood` | Quote/context-anchored notes and highlights, atomic sidecars, Markdown export. A reader saves with `sync_in`: a three-way merge per passage against the sidecar as last seen (`Notes.loaded` in `App`), under the state lock, in which nothing either reader wrote is dropped (an edit beats a delete; two different texts for one note are merged by paragraph against the baseline, so the join happens once). |

## carrel (the TUI)

| Module | What it is |
|---|---|
| `command.blood`, `pages.blood`, `start.blood` | `carrel.command.run`: the arguments, and everything that prints and exits. `pages.blood` holds the usage text, the tutorial and the version, written by `generate pages`. `start` reads the surroundings and the config and builds the `App`. |
| `main_loop.blood` | The **one** event loop, for the page and the file list alike. A turn: take in what the background has; paint, if anything changed; wait, if no input is left over; act on one event; let time pass. One event a turn, because what a click means depends on what the one before it did. It alone holds the terminal, starts work and carries out what `App` leaves for it (`clipboard`, `theme_cycle`, `goto_home`). |
| `dispatch.blood`, `pointer.blood`, `clocks.blood`, `resize.blood` | `key_action`, the ONE key dispatcher; clicks, drags and the wheel; auto-read, drags at an edge and the pauses between walks and parses; the debounce. Pure, the time handed in. |
| `errand.blood`, `scanning.blood`, `searches.blood`, `nearby.blood`, `glance.blood`, `art.blood`, `pipe.blood` | Background work: the walk; grep, tags and backlinks; the open file's reloader and its folder's `Siblings`; previews and titles; diagrams and pictures; the pipe. Each has a `turn` that the loop calls every time round and that looks at what `App` wants. |
| `app*.blood` | The state machine. `app.blood` is the type `App`; `update` (`app_update`, then `app_reader` or `app_home`) is the only thing that carries out an action; the rest has a file for each concern: `app_open`, `app_reload`, `app_geometry` (`text_size`/`text_x`/`text_y`, and a cell to a byte), `app_folds` (`reveal_byte`), `app_links`, `app_marks`, `app_copy`, `app_input`, `app_panes` (what is on top; the settings rows, derived per call, never stored), and `app_read` (`adapt`, the single funnel every parse goes through for diff detection). |
| `action.blood` | The terminal's `Action` (every `Intent`, plus its chrome) and the per-frame click-target registry (`Targets`). |
| `keys.blood` | From a key press to an `Action`: vim motion set with a count register, plus the beginner bindings — which by rule only ever claim keys that were **already unbound**, so the vim set is never diminished. Its tests are the drift guards that hold `keymap.blood` to it. An unbound Ctrl chord does nothing: each map names the letters it binds with Ctrl (`READER_CHORDS`, asked by `is_stray`). Alt is never bound; Alt-letter is read as Esc in the maps that type nothing (`esc_alias`, because a slow link delivers Esc-then-letter as one Alt chord) and does nothing in the maps that take text. A test walks every map against every chord. |
| `keymap.blood` | What the keys are called, as data: the help tables (key, description, and the action a click on the row runs), the footer hint tables, `accel` for menu rows, `upward`, and `MENU_KEYS`. Read by `App`, `footer` and `menu` without a dispatcher. |
| `view.blood`, `layout*.blood` | Viewport (a doc-byte anchor) and the frontend-side layout: block heights as a prefix sum, for one `Page`. `Layout.build` is told the folded blocks and the heights of what is drawn; `block_width` is an exhaustive match over `NodeKind`. A block past `CHUNK_BYTES` keeps per-chunk row counts from the height pass, so paint and hit-testing wrap only the chunks on screen (`Layout.rows_window`). `layout_tables` has cards and columns, `layout_ui` text wrapped for panes. |
| `render*.blood` | An `App` in, cells out. `draw` is only lent the `App`, so a frame can change no state; what it finds out, links and click targets, goes into `Painted`. Rows come from the layout and are written into the `Buffer`; a highlight restyles cells (`Buffer.set_style`) and never splits a run. |
| `blood/term` | The terminal, our own: `Session` takes it over, waits, and gives it back; `Decoder` turns bytes into events; `Screen` holds the frame last shown and the next, and makes the bytes between them, a synchronized update (DEC 2026) each. A port of what carrel used of ratatui and crossterm. |
| `theme.blood`, `palettes.blood`, `omarchy.blood` | The only files with a color. 17 palettes plus `omarchy` (derived from the desktop's `colors.toml`). The palette in use is a value, `Theme`, that the loop owns and lends to the painter. |
| `home*.blood` | The home screen over `carrel_state`'s scan and search: adaptive rescan while listed (2 s floor, `rescan_pause`), directory picker with path completion and remembered places, filter and content-search modes, frontmatter titles. `home_list` has the geometry that paint and clicks share. |
| `menu.blood`, `footer.blood`, `breadcrumb.blood`, `status.blood` | Pure selectors for the right-click/`≡` menus, the lamplight hint row, the sticky heading band, and the reader's status row (the trail at its left, the chips at its right, and what each drops when the row is short). |
| `peek.blood` | The footnote peek: the whole definition (`Document.footnote_def_range`, recorded at parse), wrapped by the core's `wrap` at the box's width with the definition's own inset taken off, and its box geometry. Every row is a slice of the text, so `render_peek.blood` reuses the reader's text, footnote-mark and search-hit stages; links and marks inside are buttons at the box's layer. Its scroll position is a doc byte, moved by `PeekScroll` (rows): the wheel over the box, its painted `↑/↓` buttons, and the page's scroll keys. Not a pane — whatever the reader does next closes it and then happens, with two exceptions: `Enter` goes to the footnote, and **while `Peek.scrolls` says the box is drawn and the footnote longer than it**, `App.peek_key` turns the reader keymap's `Scroll`/`GoToStart`/`GoToEnd` into `PeekScroll` (clamped at both ends, never spilling onto the page). Ownership is a fact of the box's size, never of the scroll position; the footer shows `◎ footnote` with its own chips exactly then, so a chip and its key cannot disagree. A box that fits takes no scroll key. A resize closes it (it is drawn at the cell its mark was clicked at); auto-read waits while it is open. Display math and mermaid show as source in it, and a table without its rules. |
| `cli.blood` | What the command line meant where that takes judgment: `FILE:LINE` / `FILE#section` (a path that exists is never split), the nearest option or file to a mistyped one, the newest document, and a pasted or dropped path in whatever form the terminal handed it over. |
| `annotation_state.blood` | Modal list/editor state for notes and highlights. `render_overlays` paints it. |
| `stream.blood` | stdin on a thread with a UTF-8 carry across chunks and an eight-chunk bounded channel; keys then come from `/dev/tty` (on macOS from the standard output). The loop (`pipe.blood`) coalesces a burst for up to 16 ms, draining at most 1,024 chunks or 8 MiB plus the final chunk before returning to input, and re-parses a growing pipe no sooner than three times its last parse after it (`reparse_due`). Reading stops at `LIMITS` (64 MB or 2,000,000 lines) with a `Chunk.Stopped` the footer reports. |
| `images.blood`, `diagrams.blood`, `math_art.blood`, `plain.blood`, `ansi.blood` | Which images and diagrams a document may show (decoding and protocols are `blood/images`, box art is `blood/diagrams`), TeX-lite math boxes, `--plain` and `--render` output. |

Key facts:

- **Geometry is either inverted or recorded, never re-derived.** If a thing's position depends
  only on `(cols, rows, flags)`, invert the geometry function that placed it (text body,
  scrollbar thumb, home list rows). If it depends on the data drawn (footer chips, path-row
  segments, links, fold markers, pane rows), the paint pass pushes its rectangle into `Targets`
  and the event loop reads it back. "every target covers what it acts on" guards the
  registry.
- **Margins adapt to the terminal; `PAD_LEFT` is the roomy default.** Prose is centered at `max_width`;
  `text_x(cols, max_width, gutter)` is the real left edge and `App.text_y()` the top edge.
  Paint and hit-testing both go through them ("clicking a column lands on the character
  painted there").
- **Compact geometry is derived, never persisted.** `side_pad`, `show_hints`, `App.band`, and
  `App.text_y` adapt reader chrome; `home.header_rows` and `visible_resume` govern both home
  painting and hit-testing. `layout.panel_size` and `wrap_ui_text` serve compact panes without UI
  dependencies. Menu scroll windows preserve their top row through hover; targets retain original
  item indices. Information-card scroll is separate from the document anchor. Settings windows
  count wrapped entry rows and keep the selected entry whole. Pane wheel events reuse `key_action`
  with an arrow event so keyboard and pointer routing cannot drift. `App.blocked_pane` shares
  modal feasibility between painting, action dispatch, and note paste; a hidden pane accepts only
  close/quit. Selected navigation rows wrap and register their complete rectangle.
  `layout.tail_text` elides by grapheme. Idle resizing is debounced (`resize.blood`), but the
  terminal's size is asked for before input is acted on, and a mouse event meant for a frame that
  is gone is dropped. A resize also clears the retained screen, including shrink/grow bursts that
  end at the original dimensions.
- **Two width budgets.** `text_size` returns an `Area`: `measure` for prose, `bleed` for the full
  width, and the height. `table_overflows` must get the bleed width. **A block's layout width is
  its painted width**: `block_width` gives a table the whole bleed (it centers by its own width)
  and code, math and images what lies right of the prose column's left edge (`measure_inset`), and
  `App.block_span_x` reads that same number back. Sizing image and math art in `relayout` goes
  through it too — never the bleed directly, or rows are wrapped wider than the rect that paints
  them and their ends are never on screen.
- **Columns-mode tables retain whole logical rows.** `column_rows` in `layout_tables`
  bypasses wrapping; `App.table_offsets` is transient viewport state, cleared on
  document changes. `visible_row` clips at grapheme boundaries for both paint and
  pointer inversion. Search reveals its column; offsets clamp to the current width.
  Table controls register their own targets, including the block they act on.
- **Every opener ends in `App.relayout`; none builds a layout of its own.** One that did would
  leave out the heights of formulas and the table mode until a resize put them right.
  `openers_tests.blood` guards it.
- **Hyphenation is asked, not cached.** `App.hyphenation()` is the reader's preference
  (`hyphenate`) and then `Document.hyphenation`, evaluated at every relayout, so
  it cannot go stale across a reload, a followed link or a growing pipe. A `Layout` holds the
  answer it was built with (`Page.language`), for the reason it holds `wrap_tables`.
- **Generated pages are retained `Desk`s:** search results, tags and the tutorial. Each
  keeps its source, notes, bookmarks and both kinds of collapsed sections in memory.
  Identical pages reuse a desk; the tutorial has one identity. A sentinel no file can be
  named lets Back/Forward return to them. Closing to the file list drops retained pages.
  `#` only *asks* (`App.tags` is `Request.Wanted`): `TagScan` reads on a thread and
  the loop answers with `HomeOpenTags`; intervening input withdraws the request.
- **A link destination is a URL on the way in, so generated pages encode their targets.**
  `links.encode_target` percent-encodes what the follower acts on (`#`, `?`, `:`, `&`, `%`, angle
  brackets, backslash, control characters); `links.resolve_local` tries the name as written, then
  percent-decoded, then without a `?query` (`links.candidates`), before the out-of-folder check.
  Search results and the tags page both come through it, because both are built from file names
  carrel did not choose.
- **One model for every place a reader can have come from.** `App.location()` captures the
  document identity and a `Place.kept` before departure. Files use their paths, generated pages a
  `\0desk/<n>` sentinel, and the pipe `(stdin)`; Home has no location. `history` and `future`
  retain these places, so Back/Forward follow unchanged paragraphs through edits, including while
  another page is open. Same-document returns resolve against the current parse without rereading.
  `push_history` caps the trail at 256 and empties `future`. The status row's trail is
  `status.trail`. A pipe's notes, bookmark places and named folds are kept apart from those of
  generated pages and files. `showing_pipe()` identifies the displayed document; `streaming`
  identifies the background producer; `is_live_pipe()` requires both. A background pipe's EOF must
  not stop keeping up with a watched file.
- **Bounded stream ingestion is not incremental parsing.** A displayed pipe reparses
  its accumulated text after each batch. Large finite pipes can therefore take more CPU
  than one unbounded drain; the limits provide turns for input and bound the decoded queue.
  They do not impose a fixed upper bound on Markdown parsing or layout latency.
- **Reader search recall is session-only.** `RecentSearches` retains twenty distinct
  accepted nonblank queries, at most 4,096 bytes each. Up/Down recall preserves the draft;
  editing starts a new draft. Going to the file list from a document that was opened by name
  makes a new `App` in the same terminal session and hands the searches on.
- **A line number means a line of the file.** `Document.line_start` maps a 1-based source line
  through the provenance table to the text it displays, and `line_of` is its inverse.
  `notes.md:42`, a `#L42` link and a search hit's line all go through `jump_to_line`, which goes
  through `reveal_byte`. A byte with no source (table padding, the gap after a block) takes the
  line of the text beside it on its display row, not the next run's.
- **A `#fragment` names one place.** `Document.heading_slugs` is the one numbering, GitHub's:
  a duplicate is numbered until the result is free, so every slug is unique.
  `fragment_target` tries headings, then `<a id>`/`name` anchors written by hand (recorded
  at parse; the tags themselves are stripped); the reader also tries it percent-decoded.
- **What a reload changed is decided by content, not position** (`App.mark_changes`): a block is
  unchanged if the document as the reader last acknowledged it had one that looks the same — kind,
  heading level, fence language, list marker (a ticked task), link destinations and text, but no
  offsets — counted — so an insertion at the top marks one block, not every block after it, and
  saves in a row accumulate until `Esc`. A reload also carries collapse state across by name
  (`fold_keys` / `apply_fold_keys`: a heading's `#fragment`, a `<details>` by place and summary),
  which is also what `state.blood` persists in `folds`. `reload_from` also carries the viewport,
  search's Escape destination and selected match by kept place, plus bookmarks by content, before
  one layout. The shared path handles both watched files and pipe chunks. Keeping up pins the end
  after layout; explicit navigation or selection stops automatic motion, and auto-read and keeping
  up are exclusive.
- **Per-document facts are found once, when the document arrives** (`lay_out_new_document`
  and `find_dead_links`, which every opener reaches): task counts, footnote marks, and
  which links lead nowhere. Dead links are only ever judged inside the library — a path
  that leaves it is never probed — and never while a pipe is still arriving.
  `App.index_links` exists for the one document no opener sees: the file named on the
  command line.
- **Background work is an `Errand`: one of a kind, and only the latest is wanted.** An older one
  is told to stop and joined once it has. `Siblings` is the one that runs unasked (a walk of the
  folder every four seconds while a document is open, resting 25× as long as a walk took, so a
  large tree is checked rarely rather than expensively). Each only ever hands `App` a finished
  answer; `update` starts no thread, and the disk is all it can touch. A worker that traps ends
  the program, so none may.
- **`App.reveal_byte` is the one gate** for every byte-targeted jump — a fold must never make
  a destination unreachable. Hidden blocks are zero rows and zero gap; the painter must skip
  them explicitly.
- **A mouse-up belongs to the press it ends.** It reaches `update` as `SelectRelease` (copy
  the selection) only when the press began a selection — `Pointer.selecting`, kept across
  a resize. The release of a click on a button is nothing, however many words are still
  selected; treated as a selection's end, it overwrote what the button had just copied.
- **Hover lights the topmost target, and only where it shows** (`Targets.hoverable`,
  `Targets.shows`). A pane's `Absorb`, and the `PaneClose` scrim behind it, are answers —
  nothing to light — not something to look past (`Action.is_backdrop`).
- **One modal pane at a time, and `App.pane()` is the one answer to which.** Keys (`key_action`),
  paint (`draw_pane`), the footer, menus, the wheel and hit-testing all ask it, so the pane on top
  is the pane that owns the keys. `opened_by(Action)` is exhaustive: an opener of another pane
  *replaces* a pane that takes no typed text (`switches`) and is refused by one that does (help
  and outline filters, the search prompt, the folder dialog, a note draft — which nothing ever
  discards). While a pane is up, the painter lays a full-frame `PaneClose` target at `Z_SCRIM`,
  between the chrome and the pane (layers: doc 0, chrome 1, scrim 2, overlay 3, menu 4), so a
  click anywhere outside it closes it and does nothing else; the pane's own footer chips, the `≡`
  (which opens the menu in the pane's place) and the lamp sit above it. Panes never cover the
  status row or footer (`App.pane_rows`), except where one genuinely cannot show its choices above
  them (`App.pane_fits`). A menu follows the same rule by its own accessor (`App.menu_rows`: above
  the chrome when the whole menu fits there, else the frame), which paint, the scroll window and
  the resize path all ask. A key named on a pane's border is painted from the same hint tables as
  the footer, so the hint-honesty test covers it.
- **A dead terminal must end the reader quietly, and every way out gives a live one back.** How
  is registered with `std.os.ExitCleanup` before raw mode is entered, so it happens on a return,
  a trap, SIGTERM, SIGHUP and SIGINT, whatever the program was doing; after a signal the program
  dies of that signal. SIGQUIT is watched for instead, since dying of it leaves a core file, and
  SIGTSTP and SIGCONT give the terminal back and take it again. `Session.wait` asks for the
  window's size each time round and takes a failure, or an end of input, for a hang-up: whoever
  started carrel may have had it ignore SIGHUP. Session closed, workers are told to stop, and if
  one has not ended the program exits without it. `leaving_tests.blood` and
  `built_tests.blood` in `blood/program_tests` try every way out.
- **Notes go to the screen that paints them** — `App.set_note` routes between `App.note`
  and `Home.note`.
- **OSC 8 is a post-draw pass**; it reads the finished frame so overlays and theme colors are
  respected. `term.settle_link` reads the span's **text and style back off the cells** (one span
  per run of one style), so the pass prints only what the cells hold and has no character filter
  of its own to drift. A destination goes through `carrel.ansi.osc8_target` (shared with
  `--render`): `clip.line`, then percent-encoding to bytes 33-126. **A target is an address a
  terminal can open, or it is not sent**: a destination with a scheme as written; a relative path
  or a placed wikilink as the absolute `file:///` URI of the file it names, fragment kept
  (`osc8_local` over `App.link_files` / `App.wiki`, both filled once per document —
  `find_dead_links` does the one look at the disk, under the folder rule, via `local_link`); and
  no hyperlink for `#fragment`, a dead link, or a path the folder rule did not look at. `--render`
  applies the same rule in `link_targets`, with the document's own folder as the boundary — and
  only when stdout is a terminal: redirected output names no local file, since a `file://` URI is
  the reader's absolute path. The links are sent only when they are not the ones the terminal
  holds.
- **The folder rule is one type, `carrel_state.wiki.Bounds`**: a link's target is folded lexically
  and refused, with no question to the disk about it, when it is absolute or leaves the library
  root (the document's own folder when there is no root). `wiki.Resolver` asks it first, so every wikilink caller is covered (`App.resolve_wikilinks`, `forward_rows`,
  `links.links_to_within`, `--render`); `local_link` is the same rule for markdown links. The
  resolver keeps a record of what it asked the disk about, and "a target that leaves the folder is
  refused before the disk is asked" reads it.
- **Hidden text has one rule, `carrel_core.hidden`**: tag characters (U+E0000–E007F) and the
  interlinear annotation controls (U+FFF9–FFFB) are removed; the three real subdivision flags
  (England, Scotland, Wales) are kept whole. **They never enter `Document.text`** — the builder's
  one text funnel (`push`) leaves them out, each shown stretch keeping its own source bytes — so
  search, selection, copy, widths and printing read what the reader is shown by construction, and
  the home search's `SourceFilter` agrees (its gap already covers non-ASCII between two shown
  characters; the property test's fragments include them). `strip` is asked again at every exit —
  the screen (`scrub`, a pass over the finished buffer before `settle_links`), the clipboard
  (`Clip`), printed output (`plain.blood`) — for the text that is not a document's: names, titles,
  paths. Bidi controls are a different matter and stay as they were: gone from the screen (a cell
  takes no cluster of no width) and the clipboard, kept in printed body text, escaped in names.
- **A cluster measures what the cells hold** (`cluster_width`): zero for a control character (tab
  and line break excepted), the soft hyphen, and any cluster of no width (a lone zero-width space
  or joiner, a bidi control, a BOM, a stray combining mark), all of which `Buffer.set_string`
  leaves out; and one extra cell per halfwidth voiced mark (U+FF9E/FF9F). A minimum of one cell
  put every later column on the row one off from its paint. Guard: "a cluster that the frame does
  not show takes no column".
- **An emoji with U+FE0F has its width declared** (`declare_wide_cells`, `ForcedWidth`). Without
  it the diff writes the column under the emoji and the rest of the row lands one cell off
  (ratatui#2651, whose diff `term` ports). Only a fast scroll shows it.
- **The terminal is never asked what it can draw**: an answer comes back through its input, and
  waiting for one once left a thread that ate every key. The cell's size comes from the window's
  report, the protocol from the environment (`Picker.from_env`): iTerm2's where the terminal is
  known to have it, colored half blocks elsewhere. `blood/images` can also write kitty's
  protocol and sixel, but nothing chooses them. Pixels never enter the core. Inside tmux the
  loop runs `tmux set -p allow-passthrough on` once at the start: the only program carrel ever
  starts.
- **The lightbox is modal.** `App.lightbox` names an image block without moving the document
  anchor; the existing image pipeline renders it fitted to the full viewport. It owns keyboard and
  pointer input, including tiny windows. Closing exposes the same reader position. No terminal
  query and no remote fetching.
- **Marginalia never modifies the source.** `marginalia` stores doc-byte ranges, quotes and
  context in per-document state sidecars; ambiguous/missing quotes stay unresolved. Failed reads
  block writes; failed saves retain drafts. Pane state and note traversal indices live separately
  from viewport coordinates. Piped notes and generated-page notes are retained across link round
  trips, in memory only.
- **Paste is text, never a command stream.** Bracketed paste is asked for with every frame and
  turned off on the way out. `paste_input` routes to the visible note editor, home input/path
  opener, or reader search/help/outline; hidden panes and normal reading accept none. Single-line
  inputs take the first nonblank line, turn tabs into spaces, drop controls and cap each paste at
  256 scalars without splitting a grapheme. Matching runs once per paste. Backspace removes one
  grapheme in every text input; Ctrl-W (`SearchKey.DeleteWord`, `NoteKey.DeleteWord`) removes
  readline's word over whole graphemes, with `/` a boundary too in the folder picker, and Ctrl-U
  (`SearchKey.Clear`, `NoteKey.DeleteToLineStart`) the input, or a note's line up to the cursor.
  In a note Ctrl-W, Ctrl-U, Home and End keep to the cursor's line; Ctrl-W at a line's start
  erases the break alone. All three go through `erase_input`, so each input's after-erase work
  (re-search, refilter, grep restart) runs once for any of them; neither chord climbs an empty
  picker.
- **Commit-message hyphens follow the Markdown parser's inline boundaries.** The diff adapter
  parses each message run with the document's own `OPTIONS`, minus math and smart punctuation, and
  protects code spans and autolinks by source offsets before escaping dollar signs and hyphen
  pairs elsewhere. A numbered line such as `2)` can continue a paragraph; a hand-written
  list-marker split cannot identify code spans.
- **Sub-image scroll clipping is deferred.** A picture partly scrolled away is fitted into the
  rows that show, and so gets smaller.
- **Carrel never reports success it cannot verify.** OSC 52 is written blind — there is no
  reply — so the clipboard notes say what was sent, and the mechanism is documented in the
  help sheet and the man page's CLIPBOARD section instead of being asserted. The image
  protocol is never probed, so the info card prints the one in use (`Protocol.name`).
  Anything added here that cannot be checked must say so.
- **A mermaid block is bounded before it is drawn** (`blood/diagrams/src/limits.blood`). What a
  drawing costs is not a function of source size — a 49 KB sequence diagram wanted more than 4 GB
  of merman, whose art this is; a 20 KB flowchart fan laid out for over a minute; 14 KB of `a & b
  & … --> c & d & …` parsed to a million edges — and a thread cannot be stopped, so every limit is
  decided before the step it protects: source bytes (comment lines aside), `&` fan-out and `{ }`
  depth off the text; items, text and nesting off the parse; a flowchart's nodes, nodes × edges
  and squared degrees (`MAX_FLOW_HUBS` — its layout time follows the tallest rank, which the model
  cannot give, so these bound it from above); a class or ER diagram's nodes² × edges
  (`MAX_RELATION_WORK` — a different layout, costly on tangled relations and not bounded by the
  item count); the sequence grid by `sequence_cells`; the work of pushing groups apart and of
  leading edges between them; then the art's cells. **Each limit is a bound on cost, set with
  headroom over ordinary diagrams; none bounds width or height**, and "ordinary flowcharts and
  conversations are drawn whatever their width" holds diagrams that must keep drawing. Per
  document: source requested, art cells kept, seconds of rendering. A block a limit kept as source
  is reported (`diagram_art.Refused` → `App.diagram_refused`) and says so on its gap row, beside
  the copy chip; a block that is merely not drawable says nothing. **The values were measured on
  merman-ascii; measure again before raising one.**
- **Selection is a doc-byte range**; `cluster_at_col` in core is the pointer-hit inverse of
  `cols_for_doc_range`. Copy goes out via OSC 52.

## carrel_gtk (the desktop reader)

`main.blood` owns the program and every `Reader`, takes the events of the toolkit and lends
both down. No code of ours runs inside a C callback: `blood/gtk` puts an event in a queue, and
what must be answered at once is data it reads (`blood/PORTING.md`, "The desktop reader").
There is no JavaScript. The page's side is a library in Blood, `blood/page`, that WebKit loads
into the process of the page (a web process extension). It works on the page's objects through
JavaScriptCore's C API, in an isolated world named `carrel`, and the two processes send each
other named lists of numbers (`page/src/side.blood` lists them). It is the one place where
code of ours runs inside C callbacks, as it has no loop of its own there. `reader.css` styles
the core's HTML.

| Module | What it holds |
|---|---|
| `reader.blood`, `window.blood` | One window: a document, its history and the page that shows it; the widgets, actions and keys. |
| `reading.blood` | Pure: page HTML, what a link click does through `state`'s shared link policy, byte to UTF-16 conversion, status wording. |
| `library.blood` | Pure: a walked folder as a tree, the filter, the overview numbers, what was viewed, and the home page's wording. |
| `room.blood`, `home.blood` | The folder being read in, and what the home page and the drawer show of it. |
| `desk.blood`, `tree.blood` | The home page, and the drawer's folder list. |
| `stage.blood`, `motion.blood` | One page becoming another, and the one spring everything uses. Interruptible; jumps when the desktop wants no animations. |
| `print.blood`, `look.blood`, `assets/window.css` | The printed buttons, lamp, ribbon and book spines; the inks, day and night; the style sheet. |
| `jobs.blood`, `positions.blood` | Reading, walking and saving on a worker; one ordered writer of reading places for all windows. |
| `data.blood`, `fonts.blood` | `assets/`, written into the program by `generate data`. |

- **Transitions are pictures.** `stage.blood` snapshots a widget once and moves the picture, so no
  page is laid out during a transition. A picture needs a ground of its own (`.floor` in
  `window.css`), or what is behind it shows through. The stage covers the web view until the page
  says it is drawn (`painted`), because WebKit paints blank frames while it loads. This
  holds with animations off too. It gives up after 2.5 seconds.
- **The drawer sizes the page once, then slides.** Laying text out at every frame is what
  makes a sidebar stutter.
- **GTK gives `:focus-visible` to every ancestor of the focused widget.** Ask for
  `:focus:focus-visible`, or whole panels get a ring.
- **A flow box with nothing focusable in it swallows Tab for good.** Set `can_focus` to
  false on it.
- **The build stays on the GTK 4.10 API.** A newer property is looked up by name and used
  when it is there (`tab-behavior` in `blood/gtk/src/listing.blood`).
- **The segment table is the contract.** `carrel_core.html.page` emits one DOM text node
  per doc-byte range; the library checks the page against it on `ready` and the reader refuses
  find, outline and links if they differ. `ready` calls `document.body.normalize()` first:
  WebKit splits a very long text node into several, and without it a 200,000-character
  paragraph fails the check (break-checked).
- **Only the app's own load is allowed.** `gtk.decide` lets through one navigation of
  type Other, with no gesture, to the URI that `Ui.load` just asked for (`Gate.expect`), taken
  once; every other navigation is refused, and `#carrel-link-N` fragments become link actions.
- **Position reports are ignored until the page has passed its check**, or a report from the
  half-built page reads as "the top" and deletes the saved place.
- **The program and its library are one version.** The library is looked for in a folder named
  for the version, beside the program or in `../lib/carrel-gtk` from it. WebKit loads every
  `.so` in that folder, so nothing else goes there. Without it the document is shown, a note
  says that part of Carrel is missing, and no place is saved.
- **Dark mode is a class, not a media query**: `App.lit` is the one answer for the
  windows and the page, which gets `<html class="dark">`. It starts from the desktop's
  preference and is saved as `gtk.lamp` once the reader turns the lamp.

## What is not ours — bump with care

| What | Where it is pinned | Why |
|---|---|---|
| Blood | `blood/workspace.blood`, `blood/package.lock`, `blood/toolchain.sha256`, and the recipes | Pre-alpha: each version changes the language and its standard library. `check-packaging` holds them all to one version. |
| `regex`, Blood's own package (`verify` is for tests) | `blood/package.lock`, by commit and hash | They come with the toolchain's tag. `carrel-blood-packages.tar.xz`, beside each release, has them for builds without a network. |
| Unicode | tables in `core`, `state` and `cmark` | A newer Unicode silently changes reflow and search. Measure the **cluster**, never sum the widths of characters. |

Ported code has no version to bump: `blood/PORTING.md` names the version each was ported from,
and `THIRD-PARTY-NOTICES` its license.

## Security posture

A markdown file is untrusted input. Carrel fetches nothing, starts no program but the one `tmux
set` above, follows no symlinks during the walk, reads no ignore file above the root,
canonicalizes link targets and asks for a second Enter before opening one outside the library,
strips control characters from URLs before OSC 8, and honors `NO_COLOR`. The desktop reader runs
no script at all (JavaScript markup is off and the CSP is `default-src 'none'`), loads images
only from inside the folder being read, and copies URLs rather than opening them. The index cache
holds paths and mtimes only.
