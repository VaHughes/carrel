# Changelog

Versions are calendar dates, `YYYY.M.D` (Eastern time).

## Unreleased

- **Carrel is rewritten in Blood.** It reads the same documents, keys, settings, reading
  places, bookmarks and notes. `cargo install carrel` stays at 2026.12.26; use the
  installer, Homebrew or a package.
- Search across files finds matches it used to pass over, such as a tag that wraps inside a
  quote, and takes about a tenth of the time for two common words. A search no longer mixes in
  what the words typed before had found.
- Your global git ignore file no longer hides documents from the file list. A folder with a
  named pipe called `.gitignore` no longer stops the reader, and neither does a color such
  as `#aébcd` in a formula.
- The page's bold and underlines no longer show through menus and panes, and pictures stay
  whole after a link from a document to itself.
- **The desktop reader has a home page and a folder sidebar.** It opens on what you were
  reading, what you read lately, the folder at a glance and what changed last. The sidebar
  lists every Markdown document in the folder and in the folders below it, indented, with a
  filter; choosing a folder sets it for the terminal reader too. The window has its own
  look, typefaces and motion, a lamp for light and dark (`Ctrl+L`), and a text size
  (`Ctrl++`, `Ctrl+-`). Back from the first document goes home.

## 2026.12.26

- Concurrent readers preserve each other's settings. When the save directory is busy
  or lacks file locking, Carrel reports the failed save and keeps the note draft.
- The desktop reader keeps the most recent document open when loads overlap. Back can
  be retried after a file is restored, and closing a window saves its reading position.
  Finding matches in long Unicode text and displaying large tables are faster.
- The terminal reader uses plain output on dumb terminals and keeps the text already
  received when stdin fails. It counts CR, LF and CRLF line endings consistently.
- Document size checks include decoded text. The terminal skips automatic image loads
  when it cannot resolve the document folder and limits memory used by library searches.

## 2026.12.9

- **Both readers follow one set of rules for links and images.** An image written
  `pic.png?raw=true` or `my%20pic.png`, as GitHub READMEs do, now shows in the terminal
  instead of its alt text. In the desktop reader, a `[[wikilink]]` can reach a note
  elsewhere in the folder you are reading (`[[../notes/Plan]]`) and asks before leaving
  it, a link to a heading with an accent in it (`#caf%C3%A9`) lands, a copied web
  address never carries control characters, and time left is rounded as the terminal
  rounds it. The image viewer says why an image has no file: remote, piped in, or
  naming nothing.
- **The desktop reader can be read in.** Links to Markdown files open (Back returns),
  web links are copied, an outline marks where you are, find paints every match in the
  page, live reload keeps your place, light and dark follow your GTK theme, and your
  place is shared with the terminal reader. A document's own scripts never run.
- The file list names a file it cannot open and says why, and the next key clears the
  note. A search that stopped at its 500-file cap says so. Typing `exact` ranks
  `exact.md` above `e_x_a_c_t.md`.
- Alt and a letter acts as Esc wherever no text is being typed, so Esc followed quickly
  by a key on a slow connection still closes what Esc would.
- An exported note reads back as exactly what was typed.
- `--help`, the man page, the README and the shell completions use US spelling.

- The GTK4 desktop preview opens local Markdown files from the command line or a
  file chooser. Build it separately from `frontends/carrel-gtk/`.
- Resizing a single-column table in card view keeps the same empty cell or divider
  at the top. The folder picker keeps its current-folder label beside long names
  when there is room.

- **The Fedora package builds again.** One test in 2026.11.24 ran `script`(1) without
  checking that it was installed, and Fedora's build machines do not have it, so the COPR
  build failed on every chroot. Three other terminal tests checked the reader's last
  output before reading it, which failed on Fedora's slower ARM builder. 2026.11.24-3
  carries both fixes as a patch; a new test fails if any terminal test forgets the check.

## 2026.11.24

- **Coming back to a search no longer lists its hits again**: opening a hit from the file
  list's search and returning added every hit another time, and the count with them.
- **A folder typed into the folder browser is kept as an absolute path.** `sub/leaf/`
  typed whole was saved as written, so Backspace stopped half-way up and the next start
  from another directory said the saved folder was gone.
- **An idle reader sends its hyperlinks once.** They were re-sent after every frame, ten
  times a second with nothing happening: a page of links wrote tens of kilobytes a second
  to the terminal, which over ssh is traffic for as long as the reader is open.
- **Auto-read says it is on, and waits under a pane.** The lamp reads `auto-reading` with
  `A stop` beside it for as long as the page moves by itself; before, once the note faded
  nothing said why. With the settings, the info card, a list or a menu open the page no
  longer scrolls on behind it.
- **The text width setting is never a dead end**: from the whole window, Enter or a click
  starts over at the narrowest (`→` and `+` still stop there). The help sheet finds `backspace`, `width` and `image`.
  A config that begins with a byte-order mark keeps its first setting.
- **`[[[x](|]]'` shows every character typed.** An empty-label wikilink followed by a `'`
  could take the text between an earlier `](` and itself out of the page.
- **Hidden characters inside `H~2~O` or `x^2^` no longer switch the script off**: a few
  tag characters within one, or before its `~` or `^`, left the delimiters showing.
- **`git log --stat` keeps its diffstat as the block of aligned lines it is**, and so do
  `--shortstat`, `--numstat`, `--name-status`, `--name-only`, `--raw` and `-p --stat`. It
  was run together with the message as a paragraph, the trailers above it lost their own
  lines and a `<mail>` its brackets, and with an unindented block every line of the message
  was shown unwrapped with its markup literal.
- **A malformed patch mail loses nothing**: a header written twice (two `Subject:` lines)
  shows both, where only the last was shown, and a message that starts straight under the
  headers with no blank line is the message, not part of the author's paragraph.
- **Focus mode (`S`) no longer crashes on a wide window** when display math is written
  straight under a table's last row.
- **Math keeps the spaces its author asked for**: `$v~\text{m/s}$` showed `v&nbsp;m/s`, and
  `\quad` between two statements was dropped, running them together. A `<br>` in a table
  cell is a space instead of joining the words either side of it.
- **A `[[wikilink]]` cannot make carrel look outside the folder.** `[[../outside/secret]]`
  and `[[/etc/hostname]]` were looked up on disk as written, by the reader, the links
  pane, the backlinks search and `--render`, and a note that happened to be there became a
  link out of the library. Such a link is no longer looked for; following it asks first
  and then opens it, as a markdown link out of the folder does, and it gets no hyperlink.
  The backlinks search applies the same rule to the markdown links of every document it
  reads.
- **A click on a footnote mark in a window too short for its box says so**, and that `%`
  goes to the footnote, instead of doing nothing. A mistyped option prints its reason
  after the usage, where it stays on screen.
- **A dead link is struck through in a file named bare** (`carrel notes.md`): there a link
  to a missing file looked like a live one, while the same document opened from the file
  list showed it struck.
- **A setting or bookmark that could not be saved says so.** With a config that cannot be
  written, `H`, `B`, the text width and the file list's order said nothing and the
  settings pane still read `saved in …`; with no home directory to keep state under, `m`
  said `bookmark 1 of 1` and it was gone at the next start.
- **Back and Forward never come to rest past the last screenful**: returning to the end of
  a document from one with a heading bar left the view a row or two too low.
- **`--plain` and `--render` leave out the Hangul blanks the screen leaves out.** A Hangul
  filler (U+3164, U+FFA0, U+1160), or a medial or final jamo with no consonant before it,
  takes no cell on the screen and is measured as none, but was still printed, so a line of
  them ran past the width it was wrapped to in any terminal that draws them.
- **A diagram piped into carrel is drawn** (`cat design.md | carrel`); on a pipe every
  mermaid block stayed source.
- **`theme = Nord` is `nord`**: a theme's name is read whatever its letter case. Switching
  theme when the config cannot be written says the choice lasts only until you quit.
- **An indexed root reads the right way round**: `\sqrt[3]{x}` showed as `x√3`, and
  an index of more than one term (`\sqrt[n+1]{x}`) spilled out after the root. In a
  display block the index is drawn (a cube root looked like a square root). Inline, a
  cube or fourth root has its own sign (`∛x`), another simple index is raised (`ⁿ√x`)
  and set apart from a coefficient (`2 ⁵√x`), one of several terms is bracketed
  (`(n + 1)√x`), and empty brackets are no index.
- **A config or state file of an absurd size is refused, not read**: a sparse `config`
  claiming 100 TB used to stop carrel before its first frame.
- **A very large table takes about half the memory to open**: a 2,000 by 2,000 table of
  one-character cells needed 1.5 GB and now needs 0.8.
- **A note with thousands of `[[wikilinks]]` opens at once in a folder of thousands of
  notes.** The folder was listed once per link that was not an exact file name — five
  seconds to open an index note of 2,000 links beside 8,000 notes — and again for every
  missing one each time the info card (`I`), the links pane (`l`) or what links here
  (`L`) asked.
- **The info card (`I`) and the links pane (`l`) stay quick on a page of tens of
  thousands of links.** The card counted the links again on every frame it was up, and
  both took time with the square of them: 20,000 distinct links froze the reader for half
  a second a frame. The card's local-link count is now taken when it opens and when the
  document reloads.
- **The links pane keeps the right targets through a live reload** that adds or removes
  a `[[wikilink]]` above the others; it showed each row the file of a neighbor.
- **Collapsing every section (`zM`) of a document with tens of thousands of headings is
  instant**, and so is every resize and reload while they are collapsed. A long
  `git log | carrel` — a heading per commit — froze for seconds on each.
- **A one-column table whose last row is empty no longer crashes carrel**: `--plain`,
  `--render`, a pipe and the columns view (`t`) all stopped on it.
- **The notes list closes on Esc, `q` or `V` in a window too small to show it**; before,
  only `Q` got out. A double click interrupted by a live reload acts where it was pressed.
- **What links here (`L`) answers in a document opened from the file list**, where it
  said `Looking…` for good, and for a file named bare (`carrel notes.md`), where it said
  nothing linked to a document its sibling linked to. It now looks through the whole
  folder you are reading in, the document's own folder first, shows each answer as it
  is found, and stops looking when the pane closes.
- **A selection dragged to the end of a paragraph survives a live reload** that changed
  the paragraph after it. So does one that ends on an accented letter, a CJK character or an
  emoji.
- **A menu that fits above the status row stays above it** wherever it is opened; an empty
  search prompt no longer says `0 searching…` or `no matches`; the help sheet keeps its
  corner and name while a filter is typed.
- **A file whose name is not UTF-8 can be opened from the command line.**
  `carrel $'caf\xe9.md'` crashed before it started; now it opens, `caf\xe9.md:42` opens
  it at that line, and a pattern, width or option that is not UTF-8 is refused by name.
- **Nothing after `--` is an option, with or without a terminal.**
  `carrel -- -weird.md pattern </dev/null` looked for a file called `pattern`,
  `carrel --plain -- -dash.md` did not open it, and a file called `--no-mouse` or `--diff`
  could not be opened at all.
- **An error never echoes an argument raw.** An unknown option, a bad width or pattern is
  shown the way a file name is, with an ESC as `\x1b`: `carrel $'--x\e[2J'` cleared the
  screen.
- **The settings pane names the theme that is showing.** It read `Theme  terminal` under
  every theme.
- **An endless pipe is cut at 64 MB or 2,000,000 lines in every mode.** `--plain -`,
  `--render -`, `- PATTERN` and `cmd | carrel | …` read all of stdin, so
  `yes '# x' | carrel --plain -` ran out of memory; they stop where the reader stops and
  say so on stderr.
- **A FIFO where the config or a state file should be no longer hangs startup.** Config,
  positions, bookmarks, folds, notes, the index cache and the desktop palette are read only
  from regular files.
- **A relative `XDG_CONFIG_HOME`, `XDG_STATE_HOME` or `XDG_CACHE_HOME` is ignored**, as
  the XDG specification says it must be. It used to be honored, which read a config from,
  and wrote positions and the index into, whatever folder carrel was started in.
- **The document card's `last changed` time says it is UTC.** It was UTC unlabeled, hours
  off what `ls -l` shows.
- **Man page and help corrected**: a click on the scrollbar track goes there (it does not
  page); `42G` goes to a row, not a line of the file; the lightbox closes on Esc, Enter or
  `q`; the notes list's **copy all**, the notes store under `marginalia/`, and
  `--tutorial` in the synopsis are documented; the config key list no longer miscounts
  itself.
- **Two carrels on the same document keep each other's bookmarks and notes.** Each used
  to save the whole list it held, so the one that saved last erased what the other had
  added since. A save now merges with what is on disk: a bookmark, highlight or note
  added in either window stays, one removed in either stays removed, and the window that
  saved shows the other's from then on. If both rewrite the same note, both texts are kept.
- **A damaged file-list cache no longer stops carrel from starting.** A cache line with
  an impossible date made the file list panic on every start in that folder until the
  cache was deleted; the line is now skipped.
- **Bookmarks of a file opened while it was empty come back with its text.** Opened in
  the moment an agent had truncated it, a document showed no bookmarks even after it was
  rewritten, and the next `m` saved the list without them.
- **A config or positions file carrel will not read is said so at startup.** One that is
  far too large, not a regular file or not readable was skipped without a word: carrel
  opened on its defaults and a theme change read as if it had been kept. The status row
  now says the file was not read and is left alone, and `T` says the theme is not saved.
- **What links here always names the file.** With more hits than rows, a long row showed
  only the end of its line of context and no file name; a row now keeps the name and cuts
  the context. A search that stopped at its 200-hit limit says `first 200 found`.
- **A bookmark that could not be saved says so.** With a state directory carrel cannot
  write to, `m` reported `bookmark 1 of 1` and the bookmark was gone at the next start.
  The status row now adds that it was not saved and why; it stays set until you quit.
- **Math can no longer bring the reader down.** A long chain of commands each taking the
  next as its argument was refused, but a `%` comment or a no-break space between them, an
  argument such as `+` or `[n]`, or `\frac\frac a b` repeated hid the chain, and the
  document, pipe or search that held it aborted. So did a no-break space after a length
  (`\kern 1pt` and one), `\char` before an accented letter, and a long run of `\def`s. A
  chain is shown as its source; a no-break or other wide space after a length is read as
  the plain space it stands for, and the formula renders. A formula that defines a macro
  (`\def`, `\newcommand`, `\let`) or uses `\char` or `\buildrel` is now always shown as
  source; `\hat a\hat b…` and other long rows of commands
  that have their arguments render however long they are.
- **A diff keeps every line of a hunk.** A removed `-- comment` (written `--- comment`) or
  an added `++ i;` was taken for a file header and dropped, and lines such as `---i;` were
  left out of the `+N −M` counts. Hunks are now read by the line counts in their `@@`
  header, and such a line is colored, and its changed words marked, as the removal or
  addition it is. A file's section ends where its hunks do: a `git format-patch` mail's
  `-- ` signature is no longer a removed line (`+1 −2` for a one-line change) and the next
  mail no longer sits in the file's block, and prose under plain `diff -u` output is
  prose. A hunk whose header counts too few lines keeps the rest of its lines. A file
  heading shows its path as named: `my--file...x.sql`, not `my–file…x.sql`.
- **A `git format-patch` mail reads as `git log` shows the commit**: each mail is a commit
  section with its author and date on their own lines, the subject as the title (less its
  `[PATCH n/m]`), the message and its trailers beneath, and the diffstat as the block of
  aligned lines it is. The headers and the diffstat were each run together as a paragraph.
  A merge's combined diff (`diff --cc`) now has a section for each file.
- **A commit message never disappears into a link definition.** A paragraph opening with
  `[`, holding an escaped `\]`, with `]: word` on a later line was read as a link
  reference definition and shown nowhere.
- **`git log | carrel` shows what the message says.** `<sha>`, `Vec<String>` and
  `/proc/<pid>/stat` are text, not HTML to strip (an autolink `<https://…>` is still a
  link); an entity is the characters typed (`&amp;`, `&nbsp;`, `&#35;` were shown decoded
  as `&`, a space and `#`); headers, trailers, indented lines and `#` comments keep `a^b^c`, `...` and their
  quotes as typed; an embed `![[my--notes]]` shows no backslash; a line holding only `+`
  or `1.` is that text, not an empty list item; and a URL typed on into `[[…]]` keeps its
  `--`.
- **A bare URL copies the address that was typed.** With an entity in it
  (`…/1--2?a&amp;b`) it copied and showed a dash for `--` whenever the same dash was
  typed elsewhere in the paragraph (`1–2`), copied `…` for `...` and a curled quote for
  `'`, and of two URLs alike but for a typed dash one could take the other's address.
  Each URL is now read from the characters typed at its own place.
- **A link's text and address reach the terminal exactly as the screen shows them.** The
  hyperlink wrapper around a link carried bidi overrides and zero-width characters that
  the rest of the screen drops, so a terminal that reorders text could show a link
  reversed; its address now goes out as plain ASCII with everything else percent-encoded
  (so `https://例え.jp/ü` still opens). A search match or a selection inside a link stays
  lit.
- **The hyperlink a terminal gets for a link is an address it can open, or there is
  none.** A link to a file beside the document, and a `[[wikilink]]` whose note was
  found, go out as the file's absolute `file:///…` address with the name
  percent-encoded and any `#fragment` kept; a web or `mailto:` address goes as written.
  A link the terminal could do nothing with gets no hyperlink: `#heading`, a file that
  is not there, a path that leaves the folder, a wikilink with no note. They used to go
  out as `gone.md`, `sub/x.md`, `#d` — and a wikilink in a document opened by a relative
  path (`carrel notes.md`) as `file://plain.md`, which names a host. `--render` follows
  the same rule (it wrapped every wikilink in the bare note name) when it prints to a
  terminal; redirected or piped, and for a document read from a pipe, only addresses the
  document wrote are hyperlinks, so saved output never carries your own paths. Clicking and following links inside carrel is unchanged.
- **A mermaid diagram can no longer exhaust memory or tie up a core.** A 49 KB sequence
  diagram with 3,000 participants made carrel ask for more than 4 GB and abort, leaving
  the terminal in the alternate screen; other shapes laid out for minutes. A diagram is
  now measured by what drawing it would cost before it is drawn, and one past a limit is
  shown as its source with a line under it saying so (`r` counts them too). The limits
  sit above what people draw — a 300-node flowchart and a 300-message sequence
  diagram are inside them with room to spare — and none is on width: a chart wider than the window
  is cut at its edge, as before. A document's diagrams share a budget too.
- **A document opened a second time from the file list draws its diagrams again**; they
  stayed as source until the file changed.
- **A document with a very long `tags:` list scrolls as fast as any other.** Every frame
  re-read the whole frontmatter once for each of its rows on screen; 80,000 tags took
  seconds to draw and seconds more for each line scrolled.
- **A double click takes the whole word through an accent typed as its own character**
  (`café` as e + U+0301 was selected as `cafe`, or as the letters after the accent).
- **The links pane and the info card count the same links.** The card counted every
  `://` address, repeats included, and no `mailto:`; it now reads `4 local · 3 external`
  off the pane's own rows, with `· 1 unresolved` for a `[[wikilink]]` no note was found
  for. A `mailto:` or `tel:` link is listed as an address to copy, not as a file.
- **The link `Tab` is on is a terminal hyperlink too**, as every other link is.
- **Text hidden in tag characters is shown to nobody and copied nowhere.** Unicode's tag
  characters spell ASCII that no terminal draws, and a sentence of them could ride inside
  any word: onto the screen's byte stream, into a copy, into `--plain` and `--render`
  output. They are dropped from all three now, as are the interlinear annotation
  controls; a file NAME holding one shows it escaped. They are left out of the text
  itself, so a phrase reads, searches, selects and copies as it is shown: `pay the bill`
  with hidden characters between the words is found by searching `pay the`, in the
  reader and in the file list's search alike. The flags of England, Scotland and Wales
  are built of tag characters and still draw; no other code after a flag is kept.
- **Invisible characters no longer shift what follows them.** After a zero-width space, a
  bidi mark, a stray combining mark or a control character on a line, clicks, selections,
  search highlights and link underlines landed one column to the right of the text for
  each one; halfwidth katakana with a voiced mark shifted them left.
- **A Ctrl or Alt chord carrel does not bind does nothing.** It used to act as its bare
  letter outside text inputs: Ctrl-D on the file list opened the folder browser, Ctrl-T
  in the reader switched the table view, Alt-Q closed the document. The chords carrel
  binds are unchanged, and Ctrl-C now quits from the notes list as it does everywhere else.
- **`[[x|]]` reads exactly as `\[\[x|\]\]` would**: wrapped in `*`, `**` or `~~` it no
  longer shows its closer and styles the rest of the paragraph, a label that ends in `|`
  (`[[notes|a|]]`) is a link again, and no phantom link follows it. A bare URL with an
  entity in it (`a--b?c&amp;d`) shows and copies its hyphens too.
- **A selection survives a live reload and a streaming pipe**: dragging over `agent | carrel`
  while it runs, or over a file being saved, copies on release instead of losing the drag.
- **Home and End in a note go to the ends of the cursor's line**, not of the whole note.
- **`git log | carrel` keeps a message's code spans and links**: breaking one span no
  longer re-pairs every backtick after it, a list item's wrapped line keeps its `code`,
  a bare URL with `--` or `$` in it links, a lone carriage return cannot open a heading
  or fence, and a 50 KB message settles in milliseconds instead of seconds. In every
  document, `[[x|]]` no longer repeats the rest of its paragraph, and a bare URL shows
  the hyphens it was typed with.

- **A file holding a NUL byte is refused as binary even when it is valid UTF-8** (ASCII
  saved as UTF-16 opened as spaced-out noise), and **long runs of math symbols**
  (`\alpha \alpha …`) render as math instead of falling back to source.

- **A drag whose button was let go outside the window ends when the pointer comes back**,
  copying what it selected, instead of scrolling on to the end of the document.

- **Auto-read (`A`) scrolls in a document opened from the file list**; it announced itself
  there and then stood still.

- **Undoing an edit brings a reader who never moved back to their paragraph**, even
  through an edit, a deletion and the undo of both; a paragraph rewritten where it stands
  stays the reader's even if its old text turns up elsewhere.
- **A selection can be longer than a screen**: hold a drag on the status row (or above
  the text) and the document scrolls under it, faster the further out the pointer is,
  until you let go.
- **Ctrl-W and Ctrl-U edit text.** In every filter, search prompt and note, Ctrl-W erases
  the word before the cursor and Ctrl-U the whole input (in a note, the cursor's line up
  to the cursor). In a note Ctrl-W stays on its line: at a line's start it takes only the
  line break. In the folder browser Ctrl-W takes one folder of a typed path at a time.

- **An image outside the folder can be shown when you ask**: its `click to show` alt
  text opens its lightbox, which names the file at any width (as `link.png → ../outside/red.png`
  where a symlink leads elsewhere, by its end where it is long); `[show]` or a second Enter there shows
  that one file until carrel exits, without redrawing the others. Nothing is remembered.
- **A table card's dividing line stays put on a resize**: with a divider on top, a resize,
  reload or resume used to come back one row lower, and the last divider a whole card higher.
- **`git log | carrel` shows no backslash a commit message did not have**, whatever mix
  of backticks, HTML comments, tags and `[[…]]` it holds, and `code` in a message's
  list items renders as code instead of showing its backticks.

- **`git log | carrel` shows fewer stray backslashes**: none inside a backtick span that
  runs across a `#` line, and none from a line break where the message's own markdown
  already ends the paragraph.

- **A document reopened from the file list shows its images again**, a theme change can
  no longer hang on a config path that is a FIFO, and saves work on filesystems that
  refuse a chmod (vfat).

- **A `<!--` in a commit message no longer turns a later `--` into a dash** when a
  backtick sits between them (`git log | carrel`).

- **Ctrl-H erases.** In every filter, search prompt and note, Ctrl-H is Backspace — what
  terminals set up for `^H`, and Ctrl+Backspace in many, actually send. It did nothing.

- **Saving keeps a file's permissions.** A `chmod 600` config or reading-history file no
  longer comes back 0644 after carrel rewrites it, directly or through a symlink; a file
  you made read-only is left alone rather than replaced; and new reading-history files
  (positions, bookmarks, folds, notes) are created readable by you only.
- **A drag can start off the text too.** Pressing on the blank row between paragraphs or
  past the end of a short line, then dragging, selects from the nearest text in the
  drag's direction; a click there still folds nothing. A folded heading that wraps shows
  its `…` after its last row instead of not at all.
- **Old Mac line endings number lines correctly.** In a file whose lines end in a lone
  carriage return, a search hit said line 1 and quoted the start of the file; `path:line`
  copies and `FILE:N` used the same wrong count.

- **The config file can no longer be rewritten behind your back.** Choosing a folder whose
  name contains a line break used to write extra lines into the config (one named
  `zz⏎mouse = false` turned the mouse off on the next launch). Such a folder, or one whose
  name starts or ends with a space, now opens for the session and the picker says it was
  not remembered. A config holding one non-UTF-8 line no longer loses every setting. A
  config that cannot be read is no longer replaced by a single line the next time a
  setting changes. Hand-written configs read exactly as before.

- **Terminal escapes no longer leak through carrel's printed output.** The search report
  (`carrel FILE PATTERN`), `--tasks`, the piped file listing and every error naming a
  file printed document text and file names raw, so a hostile file could retitle, clear
  or reset your terminal. Document text now drops control characters; a file name shows
  them as visible escapes (`\x1b`, `\u{202e}`), bidi overrides included, with a
  backslash written `\\` and a byte that is not UTF-8 as `\xff`, so two different
  names never print alike.
- **A binary piped into `--plain -`, `--render -` or `- PATTERN` is refused** as "not
  text", as the same bytes in a file already were, instead of printing U+FFFD soup.
- **The clipboard carries only what the screen showed.** `y`, a mouse selection and
  "copy as a quote" copied escape sequences and control bytes hidden in a code block, so
  a paste into a shell could end bracketed paste early and run a command nobody saw.
  Every copy now drops control characters other than line breaks and tabs, carriage
  returns (CRLF becomes LF), bidi overrides and soft hyphens; a file name or heading in a
  quote, a reference or the notes export can no longer start a new line.
- **Saved reading state is harder to lose.** One damaged line in `positions`, `bookmarks`
  or `folds` no longer wipes every other document's entry on the next save, and a file
  carrel cannot read is left alone rather than replaced. Saving through a symlinked state
  or config file (stow-style dotfiles) keeps the link. Two files whose names differ only
  in bytes that are not UTF-8 no longer share a position, the document you just read is
  never evicted by entries from a clock that ran fast, and a line written by a newer
  carrel goes back unchanged instead of having its extra field folded into the path.
- **Awkward input reads instead of failing.** A file or pipe with a stray non-UTF-8 byte
  (a Windows-1252 README) opens everywhere, `--plain`, `--render`, `carrel | cat` and the
  search report included, with the byte shown as U+FFFD and a note in the reader; only
  what looks binary is refused, in words rather than Rust's error. The home filter
  matches the path each row shows, not the folder above it, so `alp` finds `alpha.md`
  instead of everything. Ctrl and Alt chords no longer type their letter into the
  filters, the search prompts or a note. `--plain FILE -5` is refused as the width it
  is, `FILE:0` opens at the top, and `carrel . TODO` says the folder is a folder.
- **Images stay inside the folder, and inside memory.** An image whose path leads outside
  the folder carrel was pointed at, by `..`, an absolute path or a symlink, is no longer
  opened; it shows its alt text, and the image viewer says why. A path that is a pipe
  rather than a file is refused instead of stalling every image after it. A picture named
  many times is decoded once, pictures wider than the terminal are shrunk when loaded,
  and a document's images share one memory budget: twenty references to one large PNG
  used to exhaust memory and crash with the terminal left broken. The folder follows the
  file list when it moves (Backspace, the folder picker, a favorite), and a file named on
  the command line is read within the folder you are standing in when it lies inside it,
  so `carrel docs/guide.md` shows `../assets/` images and follows links there without
  asking. Reopening a document after the folder moved judges its images against the new
  folder, not the one it was first opened under.

- **Dragging a selection off the text still copies it.** Releasing past the end of a
  line, on the blank row under a paragraph, in the margin, or on the status row now
  selects up to the nearest text, as a terminal does; a drag can also start in the left
  margin. Double-clicking a word in a heading selects it without collapsing the section,
  and a menu or pane opened over CJK text or emoji keeps its left border.
- **Smart punctuation no longer throws off positions, and deeply nested math no longer
  hangs or crashes.** A run like `a---b` or `''&amp;` was mapped to its source byte for
  byte because the lengths happened to match, so a reload or a jump could land inside a
  character. Math nested thousands deep (`{{{…x…}}}`) took seconds to parse, and a long
  chain like `\sqrt\sqrt\sqrt…x` crashed the reader, while opening a document or
  searching from the home screen; such math is now shown as its LaTeX source at once.
- **Big documents and endless pipes stay responsive.** A 52 MB document opens about five
  times faster (one layout pass instead of three, and a parse that no longer measures text
  it never needs to; a tab after a combining mark that follows a link or math now lines up
  as the joined character is drawn). A single huge paragraph is wrapped a screen at a time, not whole on
  every frame. A pipe stops being read at 64 MB or 2,000,000 lines, says so, and keeps what
  arrived readable, even after a trip to a linked file and back (without a terminal, the
  notice goes to stderr) — `yes '# x' | carrel` used to exhaust memory and crash. An idle file
  list over a very large tree rescans less often instead of using a steady 13% of a core.

- **Fixes from an adversarial review (2026-11-14).** A footnote box that fits now shows
  its own `enter go to it` and `esc close` chips; with a link picked, the footer used to
  offer `enter follow` while Enter opened the footnote. Enter over a box no longer leaves
  a typed count or `g` armed for the next key. A box too small to draw no longer takes
  `q` or Enter. A live reload closes an open right-click menu, whose rows acted on the
  old text, and keeps the bookmark list's selection on a row that exists. Rendered
  display math (and any image or diagram) at the top of the screen stays there after a
  resize or reload, instead of jumping below it. The outline preselects the section the
  blank row on top belongs to. A bare URL copies exactly what the author typed even when
  the paragraph also contains an `&` or a backslash.
- **Places and bookmarks hold through edits that repeat text.** A place on a repeated
  block (a CHANGELOG's `### Fixed` under every release) stays on its own copy when the
  author adds another above; when its own copy is deleted it stays where it was rather
  than jumping to a copy far away. A file emptied and rewritten (`cmd > PLAN.md`) while
  open keeps the reading position and bookmarks, as long as you have not moved since.
  `zM` from inside a subsection lands on the section still shown, and the heading bar
  names the heading whose blank row is on top.

- Pasted line and heading references on Home now recognize spaced and extensionless filenames,
  preserving literal backslashes and quotes before shell decoding.

- Fixed broken API-documentation links and added a warning-free documentation check to CI.

- **Paste into search, help and the outline.** One bounded line enters at once,
  including Unicode and tab-separated words; pasted newlines never accept a search
  or become reader commands. Backspace removes a whole visible character, including
  combined accents and emoji. The tutorial explains help's two-stage Escape behavior.
- **Recall recent searches without retyping.** Up/Down and clickable older/newer
  hints browse twenty accepted queries and restore an unfinished draft. History lasts
  only for the session, including trips Home. Backward search shows `?` and reports
  wrapping to the end.
- **Keep reading the same paragraph during edits.** The viewport, search's Escape
  destination and selected match follow unchanged text when paragraphs move. Back and
  Forward do too, including files edited while off screen. Saved-place resolution
  avoids temporary hash/match lists and stops at the requested occurrence.
- **Keep up with watched files using `F` or the menu.** New text stays visible at the
  end. Navigation, selection or leaving the document stops automatic motion; keeping
  up and auto-read no longer compete. A background pipe ending affects only that pipe.
- **The tutorial has a way back.** Heading jumps support Back/Forward within the guide.
  Generated pages retain notes, bookmarks and collapsed sections across visits; pipes
  keep their own state separate. This state stays in memory. Home now stays interactive
  from tutorial and pipe entry points instead of exiting or printing a plain list.
- **Dropped filenames keep their literal meaning.** Existing spaces, backslashes,
  quotes and broken symlinks win over shell decoding. Joined shell quotes and quoted
  local file URLs decode correctly; remote hosts and encoded controls remain rejected.
- **Damaged or fast piped input remains usable.** Invalid UTF-8 is decoded iteratively
  without stack overflow. The queue and each input batch are bounded, with short burst
  coalescing. Reparse preserves named folds and bookmarks for files and pipes alike.
- **Empty documents and windows no longer assume a block or cell exists.** Reader
  actions remain safe during an empty rewrite, and zero-sized windows clear hidden
  controls and wait to draw. A live pipe awaiting text says it is waiting.
- **Commit messages keep command-line hyphens.** Multiline backticks beside numbered
  lines no longer turn `--` into a dash. Code spans and autolink addresses follow the
  Markdown parser's actual boundaries.
- **A still preview shows the reader before installation.** The README screenshot
  shows a table, code and tasks; `contrib/screenshot.tape` reproduces it from an isolated
  sample. The browsing animation remains linked.
- **Smaller local build caches.** Debug/test builds retain backtrace line numbers
  without full symbols or incremental caches. `./scripts/build.sh [--release]` cleans
  this checkout's cache above 4 GiB (`CARREL_BUILD_CACHE_MIB` overrides), confines both
  output directories locally, and leaves unmarked output intact. Isolated tests cover
  cleanup boundaries; no release optimization settings changed.
- **Rust 1.99 Clippy is clean again.** Empty-collection assertions show actual values
  on failure; no lint is suppressed and CI's toolchain pins are unchanged.

- **A bare `https://` URL is a link.** `https://…` and `http://…` written as
  plain text now underline, light under the pointer, and copy on a click, as
  `www.` and `<https://…>` links already did, in the page and in frontmatter.
  Punctuation that ends a sentence and quotes wrapped around a URL stay out
  of it, and a URL copies exactly as written even where carrel shows curly
  quotes or dashes in its text. A URL that runs straight into formatting
  carrel cannot see through (`https://x.com/a\_b`) stays plain text rather
  than becoming a link to the wrong page.
- **`q` closes a footnote box and stops there**, as it closes every other
  pane. It used to close the box and then the document.
- **The bookmark list and the outline list every entry with long labels.**
  The selected entry no longer takes the rows the others need: three long
  bookmarks showed the selected one three times and the other two not at all.
  When the selected entry is cut short, its last row now continues it rather
  than starting it again.
- **A footnote box in a short window stays out of the way.** At 12 to 20 rows a
  long footnote's box covered the mark it explains and the status and hint
  rows. It now keeps between the breadcrumb and the footer, on one side of its
  mark, and scrolls when that leaves it less room.
- **The continue-reading row stays current.** After reading on and coming back
  to the file list with ⌂, the continue-reading row showed the old percentage
  while the file's own row showed the new one.
- **Resuming lands on the row you left.** A position saved with the blank line
  under a long paragraph at the top came back at the paragraph's first line,
  about a screen early. The same went for a resize or a reload there.
- **No blank wrapped rows.** A run like `—  —`, which may not be broken at its
  spaces, could leave a row holding only a space and a `↩` in a narrow window.
- **Bookmarks and reading positions survive an edit made while carrel was
  closed.** Each now remembers the text of the paragraph it was on, so after
  someone (or an agent) adds or removes text above it, reopening the file
  finds the same paragraph instead of whatever moved into its place. One whose
  own paragraph was rewritten stays near where it was, as before.
- **Closing the terminal always ends carrel as a hang-up.** About one close in
  thirty, under load, carrel noticed the closed terminal while painting and
  exited with an error and status 1 instead of the hang-up status 129.
- **Home search forgets deleted files.** Its cache of each file's rendered math
  dropped entries only when the file changed, never when it was deleted or the
  folder changed.

- **Bookmarks come back.** Since bookmarks shipped, reopening a document showed
  none of its bookmarks, and opening a second document showed the first one's,
  saving them under the second's name on the next `m`. Each document now gets
  its own.
- **Reading positions and bookmarks survive carrel's own upgrades.** They were
  saved as a place in the text carrel displays, which carrel's rendering rules
  shape and which can change between releases. Now they are saved as a place
  in the file itself, plus how far into the run they sat, so they resume
  exactly where you left off and still land in the right paragraph under a
  newer carrel. Positions and bookmarks saved by older versions still load.
  An older carrel cannot read the new entries, and discards them the next
  time it saves; this version and later keep any entry they cannot read.
  A live reload keeps each bookmark on its own section when the file is
  edited above it.
- **A long footnote can be read from the keyboard.** While the footnote box
  shows how much more there is, the keys that scroll the page (`↓`, `j`,
  `Space`, `Ctrl-D`, `End`…) scroll the box instead, and stop at its ends. The
  box's `↑`/`↓` are buttons, and the hint row says `◎ footnote`. A footnote
  that fits is unchanged: `↓` closes it and reads on.
- **`--plain` and `--render` keep to the width you give them.** A word is
  never divided and nothing is added. The only line that runs past the width
  is one holding a single run too long for the whole row (a hash, a long
  token, a long string in code), and that run now gets a line of its own.
  Before, the text after it, and any word with a soft hyphen, was pulled onto
  the same over-long line. Styled `--render` cuts such a run the way the
  screen does, and writes its `-` or `↩` faint. With `NO_COLOR` it is still
  byte-for-byte `--plain`.
- **Content search on the file list finds every file the reader would.** A
  match spelled through an entity (`&ndash;`, `&#8212;`), across markup
  (`**foo** bar`, a link, a code span, inline HTML), across list markers or
  table cells, or in rendered inline math (`$x^2$` reads `x²`) was missed until
  the file was opened. Searching a large folder is also faster: files are
  read and filtered on up to four threads, and results arrive in the same
  order as before.
- **`q` closes the bookmark list**, as the man page always said and every other list
  pane does; it was ignored there.
- **A word-initial hyphen holds to its word:** `-v` is no longer split into `-` and
  `v` at the end of a row, on the screen or in `--plain` and `--render` (Unicode's
  line-breaking rule LB20.1, which the line-breaking library predates).
- **A long `<script>` or `<style>` block no longer stalls carrel.** Skipping one
  took time growing with the square of its length — seconds for 200 KB — and the
  home screen's content search could reach one in any file it opened.
- **For contributors: a third crate, `carrel-state`**, holds what every
  frontend shares above the document model: the reader's intents (the
  terminal's actions minus its chrome) and, from this release, persistence and
  file discovery. The architectural check now covers the whole closure of the
  terminal-free modules, not only their direct imports. The old check had
  passed since the first release while those modules reached crossterm
  through the key dispatcher; they no longer do.

## 2026.10.21

- **Search finds what you type through smart punctuation.** `don't`, `"quoted"`,
  `...`, `--` and `---` match the curly quotes, ellipsis and dashes on screen, and the
  reverse, so the home screen's match counts now agree with what the reader finds.
- **Inline `#tags`.** Tags written in the text are clickable and listed on the tags
  page, read the way Obsidian reads them. Nested tags (`project/alpha`) sit under their
  parent, whose count includes them. Hex colors, `#42`, `C#`, headings and code are
  never tags.
- **Hyphenation in ten languages.** Name one with `lang:` in the frontmatter (German,
  French, Spanish, Italian, Portuguese, Dutch, Danish, Norwegian, Polish, English); any
  other declared language is left unhyphenated rather than guessed. A word or token
  longer than the whole row is divided by its language's rules or ends its row in a dim
  `↩`, and an author's soft hyphen is honored instead of throwing clicks a column off.
- **The footnote box shows the whole footnote**: every paragraph, list, quote and code
  block, with a count of what is below when it is taller than the box. The wheel over
  it scrolls, and links and footnote marks inside it can be clicked.
- **`git log | carrel` keeps each header and trailer on its own line** (`Author:`,
  `Date:`, `Co-Authored-By:` …), and markdown inside a commit message can no longer
  break its commit's section. A `$` in a message reads as written (`$$`, `$HOME`),
  never as math.
- **Debian and Ubuntu packages.** Releases carry `carrel_<version>-1_amd64.deb` and
  `_arm64.deb`, built from the static musl binaries, so they have no dependencies.
- **Smaller fixes.**
  - The right-click "Go to the footnote text" goes to the footnote you clicked, and is
    not offered on a mark with no footnote.
  - The notes list says how many notes there are and how many quotes were lost.
    Export writes to `$XDG_STATE_HOME/carrel/exports/`, shows the full path and copies
    it.
  - Home-list titles never come from `#` lines inside code blocks or quotes.
  - A wrapped card-view legend keeps its `·` separators.
  - An HTML block that renders nothing (a README's centering `<div>`) takes no rows,
    and a document's top is the same whether you open it or press `gg`.
  - Narrow pane borders drop whole hints and keep `esc close` longest.
  - The home search says "1 file", not "1 files", and its counts are now the reader's
    own: a file is listed only with the matches you will find when you open it.
  - Words with soft hyphens can be searched, double-clicked and copied whole.
  - The footnote box draws tables (cards when wide) and math as the page does; a
    right-click inside it no longer reaches the text hidden behind it.
  - Outline and bookmark rows keep the start of a long heading and cut the end.
  - Card-view legends never show column padding, and an empty last cell keeps its
    label.
  - Deeply nested lists and quotes keep a readable width, marked with a dim `«`.
  - `Q` quits from the file list too. The notes title counts highlights apart from
    notes. Binary files no longer appear on the tags page, and tags sort
    accent-insensitively.
  - `git log` keeps trailers, indented lines and `# Conflicts:` lists on their own
    lines, and leaves `--` as two hyphens.
  - `--plain` and `--render` no longer split or cut words.
  - Searching to the end of a huge one-word line no longer stalls the screen.
- **Licensing.** The hyphenation data carries each upstream file's full copyright and
  license, `THIRD-PARTY-NOTICES` ships with every package, and the license expression
  names the data's licenses as well as carrel's own.
  - `cargo install carrel --version <older>` works without `--locked` again: the
    frontend now pins its exact `carrel-core`.

## 2026.10.8

- **Closing a terminal no longer crashes carrel.** Since 2026.9.1, closing the
  window carrel was open in made it abort and leave a core dump behind (a desktop
  "crashed" notice, on systems that show one). When no hang-up signal reached it, it
  could instead keep running unseen at full CPU. It now exits cleanly either way.
- **Piped input is shown again.** `cat file | carrel`, `git diff | carrel` and carrel
  as git's pager showed "This file is empty" in the builds since 2026-09-30.
- **One pane at a time.** Opening a pane while another is up used to stack them — the
  info card over the help sheet, and some ninety other pairs. Now a key that opens a
  pane replaces the one that is up (except where you are typing), a click anywhere
  outside a pane closes it and does nothing else, and `≡` always opens the menu in
  its place. The info card scrolls like the page (`g`/`G`, `Ctrl-D`/`Ctrl-U`) and
  closes on `q` or `Esc`. Panes no longer cover the status row; a key named on a
  pane's border is a button that does it; filtering panes keep their input row still.
- **The frontmatter card.** Long values wrap under their column instead of running off
  the edge, so every tag is visible and clickable at any width, and no blank rows
  follow the card. Values share one column; in a narrow window a key sits over its
  value. Copying from the card gives back exactly what was written. Only a block at
  the very start of a file is frontmatter — a `---` … `---` section in the middle is
  ordinary markdown — and a file that starts with a byte-order mark keeps its
  frontmatter and its title. Windows line endings align like any other.
- **Wide code is no longer clipped.** On a wide window with the reading column
  centred, long code lines, math and images were cut off at the right; the hidden
  words were still found by search.
- **Smaller fixes.** Text after a code block inside a tight list item was dropped. The
  status row gives way in one order as the window narrows, and a note is cut at a word
  with an ellipsis rather than mid-word. Margin marks (a change, a bookmark, a fold)
  no longer paint over each other on a narrow margin. A wide table no longer paints
  over the margin outline, and the margin outline ends a cut heading with `…`. Menus
  offer only rows that can act. Leaving a document while writing a note asks you to
  save or cancel it first. A footnote mark in backticks is not counted as a footnote.

- **For the reader beside an agent.** `carrel --latest` opens the document written
  most recently; `carrel PLAN.md:42` and `PLAN.md#section` open at the place a tool
  or an agent names. When the file is rewritten under you, the blocks that changed
  get a bar in the margin, the status row counts them and `c` steps through them;
  collapsed sections stay collapsed across the reload. A document written beside
  the one you are reading is offered on the status row. Right-click copies
  `PLAN.md:42`, a link to the section, or the selection as a quote signed with its
  source; the notes list copies every note at once. A checklist shows `7/12 tasks`.
- **A trail.** `Back` gained `Forward`. The status row shows `‹` `›` and the
  documents you came through, each a button back to itself, and thins by priority
  on a narrow window instead of going blank. Search results are kept like the tags
  page, so `Backspace` from a hit returns to them.
- **More that is clickable.** A footnote mark shows its footnote in place. A tag on
  the frontmatter card opens the tags page at that tag, and `#` opens the page from
  inside a document. Every code block has a `copy` chip. A row of the help sheet
  runs what it describes. Pointing at a link shows where it goes; a link whose
  file, heading or note is missing is dim and struck through. The scrollbar is
  notched where sections begin.
- **The file list.** Each row says how far through the document you are and how
  long ago it was written. `s` changes the order: newest, by name, recently read.
  A window of 100 columns or more previews the highlighted document beside the
  list. A path pasted or dropped onto the list opens it.
- **Collapsed sections are remembered** per document, by heading.
- **A mistyped option or file name suggests the one it is near**: `--plian` asks
  whether you meant `--plain`.
- **Fixed.** A `#L42` link and a search hit's line meant visual row 42, which is
  the same place only while nothing wraps; they mean line 42 of the file now. A
  document named on the command line never had its `[[wikilinks]]` resolved, so
  they could not be followed from `carrel notes.md`. Four help-sheet descriptions
  lost their last letter. The note a click produced ("copied …", "cannot open …")
  was wiped by the same click's mouse-up, so it was visible only while the button
  was held.
- **Also fixed, found by reviewing the above before release.** `%` and a margin
  outline click inside a piped document could not be gone `Back` from. `Back`
  could return to a place hidden in a collapsed section. A heading that reads
  like a numbered duplicate (`Setup`, `Setup`, `Setup 1`) shared its `#fragment`
  with another. `X` could not step through tasks in the last screenful. A
  `#fragment` written percent-encoded, or naming an `<a id="…">` anchor, now
  resolves; `<me@example.com>` is a `mailto:` rather than a file name; and
  `guide.md?plain=1` opens `guide.md`.
  Moving the pointer over an open pane lit the buttons underneath it. A file
  rewritten in the first second after it was opened was never reloaded. A long
  link destination blanked the status row instead of being shortened.

- **Hyphenation in narrow windows.** Where the text column is under 70 cells, a
  long word that misses the end of a row is divided to fill it, by TeX's American
  English patterns (`docu-` / `mentation`). Deliberately reluctant: only running
  prose, only a plain lowercase word of six letters or more, never code, a
  heading, a table, a name or a path, never a paragraph's last word, never three
  rows running. English rules are applied to English only — a document that does
  not read as English is left alone, and `lang:` in the frontmatter decides
  either way. The hyphen is drawn, not written: search, selection and copy see
  the word whole, and `--plain` / `--render` never divide one. `hyphenate = false`
  or the settings pane turns it off.
- **Tags.** `#` on the home screen (or Tags in the `≡` menu) reads every
  document's frontmatter `tags:` in the background and opens them as a page — a
  section per tag, most used first, with a link to each document under it. A long
  page opens collapsed into the list of tags; click one to see its documents.
  `Backspace` from a document opened there returns to the page as you left it.
  Flow lists, block lists and plain words are all read, in YAML and TOML; tags
  that differ only in case are one tag. Nothing is indexed on disk.
- **Links to files with awkward names open.** `[notes](my%20notes.md)` — the way
  other tools write a link to a name with a space — looked for a file literally
  called `my%20notes.md`; a destination is now tried as written and then
  percent-decoded. Search results linked to `C# notes.md` or `re: plan.md` could
  not open them (the `#` read as a fragment, the `re:` as a URL scheme); generated
  pages now encode their targets.
- **`carrel --tutorial` wears your settings.** It laid the page out before reading
  the config, so text width and the heading bar applied only after a resize.
- **A document opened from the file list is laid out like one named on the
  command line.** Opening from the home screen, following a link, a reload and a
  growing pipe each built a plain layout of their own: drawn math kept the height
  of its source until the next resize, and the columns view chosen with `t`
  silently reverted to cards.

- **Readable searches and navigation.** Long queries keep their active end visible
  alongside result counts, including home search and filtering. Selected headings,
  bookmarks, and links wrap; elided paths preserve their distinguishing suffix.
- **Safe input during resize.** Panes too small to show their choices block hidden
  actions and note edits, including paste. Input checks the current terminal size
  before acting, fixing an immediate Enter saving an invisible note during resize.
  Obsolete mouse targets and drag geometry are discarded; shrink/grow bursts
  returning to the original size repaint cells lost during the shrink. A real PTY regression
  exercises search, selection copying, notes, menus, and terminal restoration.

- **Compact pane controls.** Long settings labels and values wrap into complete
  entries with clickable navigation arrows. The wheel follows the open pane's
  arrow-key routing, including help on home, instead of scrolling the document
  underneath or doing nothing.

- **Small-terminal layouts.** Side margins shrink in narrow panes; short windows
  temporarily hide vertical padding, the heading bar, and then the hint row.
  Saved preferences return when space permits, and the menu launcher stays visible.
- **Usable compact panes.** Help wraps descriptions, settings keep the selection
  and values visible, information cards wrap and scroll, and panes offer close
  buttons even when too small to display their content. Menus scroll with the
  keyboard, wheel, or arrow buttons and keep pointer targets aligned after scrolling.
- **Home prioritizes files.** Short windows hide the wordmark and continue-reading
  band as needed, retaining numbered resume shortcuts and correct file hit-testing.

## 2026.9.23

- **An image lightbox.** Click an image, choose Images from the menu, or press
  Enter at one to view it full-screen. `[` / `]` and arrows walk images; closing
  restores the reader without moving its position. Local images fit the window;
  missing and remote images explain why they cannot be displayed.
- **Highlights and notes, without touching the source.** `v` highlights a selection
  or paragraph; `a` adds a note. `V` opens the notes list, `M` walks attached notes,
  and the notes list offers clickable controls. Notes save atomically in the state
  directory, reattach by quoted text after edits, and preserve unresolved quotes.
  The list exports quote-and-note Markdown; piped documents export through OSC 52.
  The note editor supports Unicode, multiline text, and bracketed paste.

- **Changed words stand out in diffs.** Adjacent removed and added runs compare
  words and punctuation, emphasizing changes within the existing line colors.
  Unicode and replacements spanning multiple lines work without changing the
  searchable text. Large comparisons fall back to line colors to keep painting
  responsive; under `NO_COLOR`, changed words remain underlined.
- **Wide tables scroll sideways in columns view.** `t` still switches between
  cards and columns. Columns now preserve complete rows: `Shift-←` / `Shift-→`,
  clickable `[←]` / `[→]` buttons below the table, and its right-click menu pan
  across them. Each table keeps its own offset. Search reveals hidden columns;
  links, selection and wide characters follow the visible text.

- **Two keys stop eating the next keystroke.** Ctrl-G and Ctrl-Z armed
  carrel's `g` and `z` two-key sequences and then swallowed whatever came
  next, with nothing on screen saying a sequence was pending — Ctrl-Z in
  particular is the suspend reflex, and carrel runs with signals off. They do
  nothing now. F3, which was unbound, finds the next match.
- **A settings pane, on `,` or from the menu.** Carrel remembered nine
  preferences and named the file they live in nowhere a reader would find it —
  not in a menu, not in the help sheet, not in `--help`, only in the README.
  The pane lists every one with the value it currently has, writes the change
  immediately, and prints the path of the config file along the bottom. Every
  row is clickable. The margin outline had no key at all and this is its first
  way in from inside carrel.
- **`carrel --tutorial` opens a built-in first document.** Carrel is a reader,
  so the honest way to explain it is to hand you something to read: a page
  that describes each thing on the page it is describing it on. It is offered
  from the empty-folder dead end too, as `[ show me how carrel works ]` — the
  likeliest place a first run lands.

- **Carrel stops pretending things worked.** Copying goes out as an OSC 52
  sequence the terminal may simply drop — carrel writes it blind and there is
  no reply to read — so it said "copied" whether or not anything arrived. It
  still cannot detect this, but it now says where the clipboard comes from,
  in the help sheet and in a new CLIPBOARD section of the man page. Images
  are almost always coloured half-blocks (the kitty and sixel probes are
  deliberately never run, because the query hangs on stdin) while the README
  promised the kitty protocol; the document info card now names the protocol
  actually in use. A file whose name is not markdown is still read as
  markdown, and now says so instead of doing it silently. An empty document
  says "This file is empty." rather than painting a blank page at 100%, and
  pressing help in a window too small to hold it says so rather than looking
  like a broken key.
- **Failures are in words.** `carrel: plan.md: No such file or directory (os
  error 2)` is now `carrel: plan.md: there is no such file`, and a binary
  reports "this is not text — carrel reads markdown and other text files"
  rather than "stream did not contain valid UTF-8". The same wording is used
  for failures inside the reader.

- **Carrel speaks plain words now.** The reader is for people who arrived at
  the terminal because an AI agent lives there, and the vocabulary had not
  caught up with that: the home screen's status bar literally printed
  `normal` (vim's mode name) whenever it had nothing to say, reopening a file
  greeted you with `resumed — gg for top`, and the first chip in the hint row
  was `j/k scroll`. Those now read as nothing, "resumed where you left off ·
  Home for the top", and `↑/↓ scroll`. Throughout, one word per idea:
  *collapse* and *expand* instead of fold/unfold, *folder* instead of
  directory/library/root/place/level, *heading bar* instead of breadcrumb,
  *hint row* instead of key hints/hint footer/lamplight row, *bookmarks*
  instead of marks, *focus* instead of spotlight, *drawn ↔ text* for diagrams,
  *cards ↔ columns* for wide tables, *keep up with the end* instead of follow,
  and `h help` instead of `h more`. The keys are all unchanged.
- **The keys a beginner presses do something.** Backspace and `←` go back
  (`Ctrl-O` was the only way, and nobody guesses it), `→` follows a link,
  `+`/`-` widen and narrow the text, and PageUp/PageDown work on the home
  screen as they always have in the reader. Every one of these was unbound
  before, so none of them takes anything away from anyone who knows vim.
- **Ctrl-C copies when there is something to copy.** Carrel runs with signals
  off, so Ctrl-C was its own binding and it quit instantly — meaning the
  reflex everyone brings from every other program, select-then-Ctrl-C,
  destroyed the program instead of filling the clipboard. With nothing
  selected it still quits.
- **A click on the scrollbar track goes there** instead of paging one screen
  toward the pointer.
- **The home screen names its way out.** Its status row now reads
  `T theme · q quit`, both clickable, matching the reader's. With the hint row
  turned off on a narrow window there had been nothing on screen naming quit
  or help at all.

- **Dead ends offer their way out.** An empty library paints a `[ choose a
  directory ]` button that opens the picker, and a filter that matches
  nothing paints `[ clear ]` to erase itself. The focused code block carries
  a `[copy]` chip on its trailing blank row — same action as `y`, for the
  hand already on the pointer.
- **The help sheet types.** Every keystroke narrows it to the matching rows,
  fuzzily, with group headers dropping out of the way; arrows and `Ctrl-J` /
  `Ctrl-K` scroll, `F1` or a two-stage `Esc` closes. The letters belong to the
  filter now, so `j`/`k`/`h`/`q` narrow instead of acting from inside.
- **The breadcrumb band is clickable.** Every section it names jumps there on
  a click — through the same gate as the outline jump, so folds open and
  `Ctrl-O` comes back — and hover lights the segment under the pointer.
- **Search results read as a document.** `Tab` in home-screen search opens the
  hits as generated markdown — a section per file with a link per match — on
  the same machinery that reads a diff, so the outline, folding, breadcrumb,
  links and a second search all work on results with no new UI. Every match
  links to its file at its line (`path#L12`, GitHub's own anchor shape, which
  links everywhere now understand); the document itself is pathless, so `q`
  returns to the search it came from.
- **The directory picker is a library browser now.** `d` used to open on a
  path prompt prefilled with the launch directory, and reaching anywhere
  meant typing a path prefix from memory. It opens on the neighbourhood
  instead — the parent (`..`), where you are (`●`, marked "here"), its
  children, the remembered places (`★`), then the top of `$HOME` — browsable
  before a single keystroke. Typing filters the rows fuzzily, as the file
  filter does; a filter with a `/` in it (or starting with `~`) completes a
  path against the filesystem, so absolute paths still type straight in.
  `Tab`/`→` drills into the highlight without choosing it, `←` (and
  `Backspace` on an empty filter) climbs, and everything is clickable: rows
  select on one click and open on two, hover lights them, the dialog has
  `[ open ⏎ ]` and `[ cancel ]` buttons plus a corner `✕`, and a click
  outside it backs out.
- **`cargo install carrel` builds again without `--locked`.** On 2026-09-02
  the mermaid renderer's upstream published `merman-ascii 0.8.0-alpha.6`, and
  the `merman 0.8.0-alpha.5` carrel pins asks for its sibling crates by caret
  range, so an unlocked install resolved the new one and failed to compile —
  for every carrel version, from that day. The prebuilt releases, the
  installer, Homebrew, COPR and the AUR recipes were never affected: they
  build from the lock file. Carrel now pins `merman-core` and `merman-ascii`
  exactly, beside `merman`, so the resolver cannot drift. Until this ships,
  `cargo install carrel --locked` is the working form, and the README says so.

## 2026.9.3

The click-first release: carrel is meant for people who arrived at the
terminal because an AI agent lives there and now need to read what it wrote.
They click. So the things that look clickable are, the things that are
clickable look it, there is a menu on the right button and a `≡` to open it
with the left, and the machinery every later clickable surface will need is
in place underneath.

### Things that behave differently

- **Click a link.** Anywhere it is painted, selected or not — no need to select
  it with `Tab` first. A markdown file beside it opens in the reader, exactly as
  `Enter` has always opened it. A URL is **copied to your clipboard**, with a
  note saying so, to paste where you meant it to go; the `l` pane does the same
  for an external destination, which it used to only name.
  **Carrel does not launch a browser**, and it still fetches nothing. Opening a
  URL would mean spawning a program on behalf of a document carrel did not
  write — usually one an agent assembled out of pages nobody read — and then
  deciding, for every scheme anyone invents, whether that program should see it.
  Copying decides nothing. Carrel still depends on no HTTP client and no TLS
  library, and `cargo tree` is how you check that rather than taking our word
  for it. (Local links that leave your library still ask for a second Enter,
  exactly as they did in 2026.9.1.)
- **The fold markers are buttons.** The `▸` / `▾` in the left margin folds and
  unfolds what a click on the heading beside it folds. It always looked like a
  button; now it is one.
- **A click in a pane opens the row under the pointer** — the outline, the
  bookmark list, and both link panes — rather than the row the keyboard cursor
  happened to be resting on. And an open pane now takes every click inside it:
  clicking one used to start a text selection in the document behind it.
- **`--no-mouse`, and `mouse = false` in the config file.** Carrel captures the
  pointer by default, which is what stops your terminal's own selection and
  context menu from working. This hands it back. Every action stays reachable
  from the keyboard, and the flag wins over the config key for one run.

- **The footer is a row of buttons.** Every hint along the bottom — `spc page`,
  `/ search`, `o outline`, `h more`, and the rest, whichever set the current
  state is showing — does its thing when you click it. So do `T theme` and
  `q quit` in the status row, which have been painted as words for a while on
  the grounds that a key nobody can see is a feature nobody has. The lamp was
  already clickable and still is; it just stopped being a hardcoded rule about
  the bottom-left three cells and became a painted thing that registers like
  every other.
  A hint's click does what its **first** key does, so `j/k` scrolls down and
  `n/N` goes to the next match. A row that names no key — `type` — is a
  sentence, not a button, and stays inert. A test presses each hint's key
  through the real dispatcher and asserts it produces exactly the action
  clicking it would: the footer cannot advertise one thing to the keyboard and
  do another to the mouse.
  **And they look like buttons now.** Each hint is a chip — the status bar's
  own surface under the key and its label, a cell of padding either side, a
  bare cell between one chip and the next — rather than a phrase strung
  between `░` caps with `·` dots. The old row read as a sentence with keys in
  it, and nothing about a sentence says "click me"; a strip of raised chips
  does. A hint that names no key (the first-run `click anything`) is still a
  sentence and still paints as one. The padding is part of the button, so a
  click on a chip's edge lands. No new colour: under `NO_COLOR` the chips
  come out reversed, which is what a button looks like in monochrome.

- **Menus, and an `≡` to open one.** **Right-click in the document** and you
  get a menu for whatever is under the pointer: a heading offers to fold its
  section, a link offers to open or copy it and to show what points at it, a
  code block offers to copy itself, a table offers the card view. It is
  positioned before it opens, so its rows act on what you clicked rather than
  on wherever the view happens to be. **Right-click anywhere else** — the
  status row, the hint footer, the breadcrumb, the margin, the scrollbar, the
  home screen — and you get the global menu: document info, spotlight,
  auto-read, themes, the key hints, the breadcrumb, help, and the way out.
  The same global menu opens from the **`≡` at the right end of the status
  row**, with an ordinary left click, because nobody should have to guess that
  right-clicking does anything.
  Inside a menu, `↑`/`↓` move, `Enter` chooses, `Esc` or `q` closes, and a
  click outside closes without choosing. Moving the pointer over a row lights
  it. Nothing is lit when a menu opens. **Every row shows the key that does
  the same thing** — which is how a clicking reader becomes a keyboard reader
  six months later without ever being told to — and those keys come from the
  keymap itself, so a menu cannot advertise a shortcut carrel does not bind.
  A greyed row says what carrel could do here and declines: `Follow the end`
  on a document that is not growing, `Back` with nothing behind you.
- **`Back` has a way in that is not a chord.** `Ctrl-O` went back after
  following a link, and it is not a key anyone guesses. It is the first row of
  the global menu now.
- **Copy a local link.** Clicking a link to a file beside it opens it; the
  menu's `Copy link` puts its path on the clipboard instead. A URL is still
  copied and never opened.
- **What the pointer is over lights up.** A link, a footer button, `T theme`,
  the `≡`, a row of an open pane or of the home list — if a click would do
  something there, moving the pointer over it says so. It is decoration and
  never a decision: every click resolves from its own coordinates, so a
  terminal that does not report pointer motion loses the highlight and nothing
  else.
- **The path above the file list is a row of buttons.** The home screen has
  always shown which directory it is listing; now each segment of it goes
  there — `~ / Work / carrel / docs`, click `Work` and you are in `Work`. The
  `↑` at the head of the row goes up one level, and `Backspace` does the same
  from the keyboard. On a narrow terminal the row drops whole segments from
  the shallow end and marks the cut with `…`, because the end you are in is
  the end you navigate from. Walking the tree this way deliberately does
  **not** change where `carrel` opens next time — `d` is still how a
  directory becomes your default.
- **A `⌂` on the reader's status row goes back to the file list.** With a home
  screen behind the document that is what `q` already did; for a document
  opened directly, or piped in, `q` quits — so the icon opens a list rooted at
  the document's own directory instead of ending the program. Both status-row
  icons stand down on a terminal too narrow to keep the reading percentage,
  since each has another way in.
- **One line, on the first run, and then never again.** A launch that has
  never remembered a reading position says `click anything · right-click for a
  menu` where the key hints go. Doing anything at all retires it — and reading
  something is what makes the next launch quiet.

### Four things that were quietly wrong

Clicking exposed these; they were harmless only because so little was
clickable.

- **A click on the far right of the status row paged the document.** The
  scrollbar claimed its whole column, top to bottom, instead of the track's own
  rows.
- **A click in the margin outline's columns, below the text, jumped to a
  heading.** Same shape of bug: bounded at the top and not at the bottom. It
  needed a document with more headings than the terminal is tall to show up at
  all, which is why it survived.
- **An open pane ignored `j` and `k` when you had come from the home screen.**
  The two event loops disagreed about which keymap owns a keystroke: opening a
  file directly gave the backlinks, forward-links and bookmark panes their own
  keys, opening the same file from the home screen gave them the reader's, so
  `j` scrolled the document *underneath* the open pane. Both loops now ask one
  function.
- **A double-click needed both presses on exactly the same cell.** A hand
  drifts, and the drift turned it into two single clicks. One cell of slack now.
- **A directory outside your home painted its root twice** — `/ / tmp / docs`
  in the path row, because the root segment is spelled `/` and the separator
  after it is too. The root is its own separator now: `/ tmp / docs`. Found by
  looking at the README demo rather than at a test.

### Under it

- A click-target registry: the painter records where it put a thing, and the
  event loop reads that back, instead of a hit-test re-deriving geometry the
  painter already computed. Continuous surfaces — the text body, the scrollbar
  thumb — keep the geometry-function-and-its-inverse they already had, which is
  right for them. One `TestBackend` round-trip now guards every registered
  target at once, and every clickable surface added later inherits it.
- Moving the pointer no longer repaints the whole screen once per cell crossed.
  Mouse capture asks the terminal to report every motion, and carrel was
  drawing a full frame, plus its two synchronized-update escapes, for each one.
- **A link underneath an open pane used to be drawn back on top of it.**
  Terminal hyperlinks are re-emitted after each frame from the coordinates the
  link was painted at, not from what is on screen — so any panel covering a
  link put its text back over the panel, in the panel's own colours. Every
  overlay had this; menus open on top of prose every time, which is how it was
  finally noticed.
- **Links were painted in the wrong colour in 15 of the 17 themes.** Terminal
  hyperlinks are re-emitted after each frame by repainting the link's own
  cells, and that repaint hard-coded carrel's amber — so every visible link
  was painted in the theme's colour and then immediately painted back in
  amber. It has been that way since hyperlinks shipped. The repaint reads the
  finished frame now instead of guessing, which is also what lets a hovered
  link stay hovered.
- **The fold markers were printed wrong in the man page.** `▸` and `▾` rendered
  as the literal text `5b8` and `5be` in every `man carrel` since they were
  documented — a two-character escape given a four-character name. `man` hides
  the warning that says so by default. Fixed, and guarded.
- Changing the theme now travels the same route as everything else instead of
  being intercepted by each event loop before the state machine saw it. That
  was invisible until a menu row needed to do it — and would have done nothing.

## 2026.9.1

An adversarial audit of the whole tree — every module read line by line, then
attacked with hostile documents, malformed input and a real pty. Fifteen
changes; every fix carries a regression test that was watched failing first.
Alongside them, one maintainer report the audit did not find — what the
directory picker means by "here" — and the documentation sweep that followed it.

### Things that behave differently

Five changes you may notice, listed first because they are the ones that could
surprise you:

- **A link that leaves your library asks before it opens.** Carrel is rooted at
  the home screen's root, the opened document's own directory, or the working
  directory for a pipe. Links inside it follow exactly as before; one resolving
  outside names the path and waits for a second Enter. See below for why.
- **`carrel FILE PATTERN` exits 1 when nothing matched**, as grep, rg and ag
  all do. If you scripted around the old always-zero exit, that changes.
- **An unknown or misplaced option is now an error** instead of being read as a
  filename or a search pattern, and a `[W]` argument that is not a number says
  so instead of silently using 80. `--` ends the options, so a file whose name
  begins with a dash is openable for the first time.
- **`d` opens on the directory you ran `carrel` in.** It used to open on the
  directory the home screen was showing, with your remembered places leading
  the list — so with a saved `root = …` on file, the first thing the picker
  offered was the last place you read in, not the one you had just `cd`-ed to,
  and enter went there. The working directory now leads its own subdirectories,
  so enter alone reads where you are. Remembered places lead the *empty* menu:
  one `Esc` clears the input and brings them back, as it always has.
- **The minimum supported Rust is 1.95**, not the 1.90 three files claimed. The
  floor comes from `merman`, a dependency pinned exactly; 1.90 could never have
  resolved, so a `cargo install` on it failed for the user rather than for us.
  CI now builds on 1.95 so the claim stays honest.

### Fixed

- **Auto-read never worked, and pinned a CPU core when you pressed it.** The
  `A` tick was nested inside the debounced-resize branch, so it fired only
  while a window was being dragged: the page never drifted, and because the
  clock therefore never advanced the event loop spun at 100% of a core until
  you noticed the fan. Measured at 399 CPU ticks per four seconds against 0 for
  any other key. The unit tests could not see it — they call the action
  directly, which is the one caller that worked — so the guard is now a pty
  test that presses `A` and waits with no resize in sight.

- **Pressing `y` after following a link could abort the reader.** The block
  cursor is an index into the document it was set against, and neither opening
  a document nor reloading one cleared it, so a copy after following a link to
  a shorter file indexed a block that no longer existed. The selection had the
  same shape and was already half-fixed: reload cleared it with a comment
  saying why, and open never learned. Both now go through one function, which
  is what stops them drifting apart a third time.

- **Any markdown file could read any file on the system.** `[x](/etc/passwd)`
  rendered it — no `..` required, because joining an absolute path discards the
  base entirely. The README says in bold that carrel reads only the directory
  you point it at; the sending half of that was true and well defended, and the
  reading half was not. A markdown file is untrusted input: a shared vault, a
  downloaded README, anything you did not write yourself. Wikilinks went
  through the same hole. Both are contained now, and both canonicalize, so a
  symlink pointing out of the tree is caught too.

- **Large documents open in a fraction of the time.** Two separate quadratics,
  both on the path you reach by opening a file. The chunking that exists to
  *bound* work on a huge paragraph was itself recomputing its boundaries once
  per chunk, so a block of k chunks paid k+1 full scans of it — and that is the
  resize path, walked twice per relayout. And a line with no ASCII whitespace
  (a CJK paragraph with embedded ASCII, a pasted minified or base64 run) made
  the script scanner rescan to the start of the line for every candidate.

  |            | before | after |
  |---|---|---|
  | 8 MB single paragraph | 6361 ms | 138 ms |
  | 20 MB single paragraph | never finished | 321 ms |
  | 256 KB whitespace-free line | 8631 ms | 11 ms |

- **The terminal comes back however carrel exits.** A default-disposition
  signal ran neither the guard nor the panic hook, so `pkill carrel`, a session
  manager at logout, or killing a wedged reader left the alternate screen up,
  mouse capture on and the cursor hidden — needing `reset`. All four of
  SIGTERM, SIGHUP, SIGINT and SIGQUIT restore fully now. A panic mid-frame also
  left synchronized-update mode set, so the shell prompt might never appear.
  And `carrel doc.md | head` panicked with a Rust backtrace note: Rust ignores
  SIGPIPE, so a closed pipe was a panic rather than the ordinary end of a
  filter. It exits 0 now, like every other Unix tool of its shape.

- **Ctrl-C in the search prompt typed a `c` into the query.** It was the only
  one of seven key dispatchers without the binding, and it never inspected the
  modifier. Raw mode clears ISIG, so no SIGINT was generated either and the
  reflex did nothing at all.

- **A link to a FIFO wedged the reader forever.** The size guard measured with
  `metadata().len()`, which is zero for a FIFO, `/dev/zero` and most of
  `/proc`, so the guard passed and the unbounded read behind it ran anyway —
  with the terminal already in raw mode and the event loop stalled, so no
  keystroke could reach it. `/dev/zero` read until the OOM killer arrived.

- **Clicking a wide table selected the wrong text.** Paint put tables, code,
  math and images in the bleed column and re-centred a wide table; the
  hit-test bounded every click by the prose column. They agreed for prose and
  diverged for everything else at 95 columns or wider — any maximized
  terminal — so a click landed thirteen columns from the pointer and the outer
  thirds were rejected outright. Geometry lives in one function now.

- **`--plain` and `--render` passed a document's escape bytes to your
  terminal.** `plain.rs` promised "never an escape byte" and then copied
  document text straight out, so a markdown file you merely read could set the
  terminal title of whatever it was piped into. The TUI was safe only
  incidentally. An entity-encoded `&#27;` in a link destination could also
  smuggle an escape into `--render`'s OSC 8 hyperlinks. Both are stripped now,
  at one shared point each, and `NO_COLOR --render` really is byte-identical
  to `--plain` as documented — it had been dropping blockquote bars.

- **State on disk survives a crash and a second reader.** All four files were
  read-modify-write through a call that truncates in place, so two carrels
  interleaving lost one's whole session and a crash mid-write destroyed the
  file. They are written to a temp sibling and renamed now. A path containing
  a TAB also corrupted the bookmarks file permanently, appending one line per
  save forever, and the comment arguing that could not happen had the argument
  backwards.

- **An ignore file above your root no longer empties the home screen.** The
  walk read `.gitignore` in every ancestor directory and `core.excludesFile`
  from your global git config, so a `*.md` line anywhere above the root
  silently showed you nothing, with no note and no way to find out why.

- **`X` walked tasks out of order**, skipping the first and looping wrong in
  both directions — its test asserted only that three distinct tasks appeared,
  which the broken walk satisfied.

- **`math_art` was quadratic per row and cubic on nested fractions**, laid out
  for every equation on the UI thread on open and resize, and its width could
  silently cap while the content kept growing. Nested fractions at depth 2,000
  took 1.63 s and are now refused in microseconds, falling through to the
  literal-source rendering that already existed for maths that will not parse.

- **The release workflow published without running a single test.** CI triggers
  on pushes to a branch, which a tag push does not match, so `dist` built and
  uploaded six target archives with nothing having checked them. The packaging
  recipes at the tag also built the *previous* release — one of them five
  releases stale — because the version stamp landed in a commit after the tag,
  and the guard compared the recipes only to each other.

- **Documentation that was not true.** The README's only config example named a
  theme that does not exist, and the seventeen real palette names appeared in
  no user-facing document at all. `--help` said `q` quits when it closes the
  file, and never mentioned `Q`. The `.desktop` entry passed multiple files, so
  selecting two markdown files in a file manager searched the first for the
  second's filename and vanished. The man page was missing three config keys
  and the entire mouse section that a test exempted it from carrying.

- **Bounded what was not.** The navigation trail, the OSC 52 clipboard write,
  the index cache directory and the bookmarks file all grew without a limit in
  a project that caps everything else and says why. The index cache was also
  named by a hash std documents as unstable across releases, so a toolchain
  upgrade silently orphaned every one of them.

### Also

- **On Omarchy, carrel wears what the desktop is wearing.** The `terminal` theme inherited
  your terminal's background and foreground, but every accent — headings, links, the search
  lamp, the syntax colours — was carrel's own house green and amber whatever theme the rest
  of the desktop had on. On a purple desktop that read as a window that had not been told.
  Omarchy publishes the active theme as a terminal palette at
  `~/.local/state/omarchy/current/theme/colors.toml`, the same file its alacritty, btop and
  helix themes are generated from; carrel now derives a palette from it, offers it as
  `omarchy` in the `T` rotation, and opens wearing it when no `theme` is on record. It is
  re-read once a second, so `omarchy theme set` restyles a reader that is already open —
  no restart, no keypress. Everything derived is blended toward the page or toward the ink
  rather than toward black or white, so a light Omarchy theme comes out light; and a slot
  whose colour would be illegible against that theme's own background falls through to one
  that is not, because an invisible link is not a link. Nothing outside that one file is
  consulted, and on a machine without Omarchy the option is not offered.

- **A spun wheel scrolls faster.** Every wheel notch moved exactly three lines, so crossing
  a long README meant a great many of them. Notches arriving in quick succession now
  compound, three lines at a time up to twelve; a pause, or a change of direction, drops
  straight back to three so a correction stays precise. The home screen is deliberately not
  accelerated — the wheel moves the selection there, and a selection that gathers speed
  overshoots the row you were aiming for.

- **The search counts matches while you are still typing.** The hits were found and
  highlighted on every keystroke, but the status bar kept showing the scroll percentage
  until you pressed Enter, so the one question you have while typing a needle — is this
  finding anything — went unanswered until you had committed to it. It now reads
  `12 matches` as you type, and `no matches` when there are none. `3 of 12` still takes the
  slot back the moment you accept one.

- **The manual documents the home screen, and its bookmark-list key appears at last.** `"`
  was written into `carrel.1` as a bare `.B "`, which troff reads as the start of a quoted
  argument: the description painted with no key beside it, for as long as the key has
  existed. The home-screen section listed four of its fifteen keys — movement, `Enter`, the
  `1`/`2`/`3` resume rows, `T`, `H`, `h`/`F1`, `q` and `Esc` were all missing. `?`, `Home`
  and `End` were bound and undocumented, and `Ctrl-E`/`Ctrl-Y` were described as scrolling
  "without moving the reading position", which is not a thing carrel has. `--help` gained
  the link keys (`Tab`, `Shift-Tab`, `Enter`), `Esc`, `H`, `B`, `PgDn`/`PgUp`, the `-h`/`-V`
  short forms and `carrel --render -`. Undocumented until now: `max_width` raises anything
  under 20 to 20, and a key repeated in the config takes its first line — except `place`,
  where every line counts.

## 2026.8.31

- **The directory picker opens where you already are.** `d` used to open on an empty input,
  so `/live` meant the filesystem root and reaching a sibling of the directory on screen
  meant typing the whole path from `/`. It now opens holding the current directory, and
  both `live` and `/live` continue from there. Remembered places still lead the list until
  you type. Esc clears the input back to empty, which is how you head somewhere unrelated.

- **A file you just wrote appears in the list without a restart.** The home screen walked
  the tree once, at startup, so a document created while it was up stayed invisible until
  you quit and reopened. It now takes another quiet look every couple of seconds: a new
  file arrives at the top of the list, a deleted one leaves it, and a file you have just
  edited moves up to where its new modified time puts it. Nothing blinks while it happens —
  no `⟳ scanning…`, no jumped selection — and a walk that finds nothing changed costs
  nothing, so the list stays current without the index cache being rewritten on a timer.

## 2026.8.27

- **The logo and the demo render on the crate page.** They had been broken on
  <https://crates.io/crates/carrel> since launch while rendering correctly on GitHub, and
  three ordinary links were broken beside them. crates.io resolves a relative link in a
  readme against the crate's own directory in the repository, not the repository root —
  and carrel's readme lives at the root and is inherited by both crates, so every relative
  path was served one directory too deep. They are absolute URLs now, which is the only
  form that is correct in both places. `check-packaging.sh` fails on a relative one.

- **The AUR recipe would have failed its integrity check.** `.SRCINFO` is a flattened copy
  of the `PKGBUILD`, so a hand-edited version number left the source line fetching the
  v2026.8.21 tarball while the checksum beside it was v2026.8.26's. It has never been
  installable from the AUR — registration there is still closed — but it is correct now,
  and `check-packaging.sh` fails if the two files disagree again. The Fedora spec's
  changelog also regained the two releases it had skipped.

## 2026.8.26

- **A `<details>` block folds like a section.** The summary line wears the same markers a
  folded heading does — a dim `▸ …` folded, a `▾` open — and folds the same way: `za` at
  the top of the view, click the summary, `zM` to collapse every one of them at once.
  Search always unfolds its way in, exactly as it does for sections. Nested details fold
  independently; a `<details>` with no visible summary text offers no fold at all, because
  a fold with nothing to keep visible is not a fold. The regions are recorded in the core's
  document model as byte ranges, so they survive a resize by the same construction that
  keeps search hits and bookmarks alive.

- **`%` jumps between a footnote reference and its definition.** Under a reference, `%`
  takes you to that reference's definition; inside one, back to its first reference; above
  everything, to the first pair in the document. Either way a history entry is pushed, so
  `Ctrl-O` returns — a jump is a link follow in spirit. References inside code samples are
  prose about footnotes, not footnotes, and are skipped.

- **`l` asks what this note points at** — the mirror of backlinks `L`. Every distinct
  destination in the document, in reading order: wikilinks resolved the way the reader
  resolves them, relative links against the file's own directory, external URLs shown but
  never opened. Enter follows a local target through the ordinary history machinery;
  pressing it on an external link says so instead of fetching.

- **`"` lists your bookmarks.** `'` walks them blind; this shows every mark in the document
  with its context line, pre-selected at or after where you are reading, Enter jumps,
  Ctrl-O comes back. Rows derive from the live list each frame, so clearing a mark under
  the open pane is reflected before your next keystroke.

- **The pickers fuzzy-match now, ranked best-first.** The home screen's name filter and the
  outline picker both took exact substrings; both now take an in-order subsequence and rank
  by alignment — matches at word boundaries (`/`, `_`, `-`, `.`, camel humps) beat word
  interiors, tight runs beat scattered ones, and the *best* alignment wins rather than the
  first: `xaabbx` queried for `ab` finds the adjacent pair, skipping the leftmost `a` that
  strands the rest. A hand-rolled dynamic program, two rows of cells, no dependency — a
  folder of 100,000 notes still refilters on every keystroke. Ties keep the mtime order
  they had.

- **`I` shows the document card**: words, total reading time, headings, code blocks,
  tables, images, math, links local and external, tasks done-of-total, footnote counts,
  bookmarks, when the file last changed. Derived fresh every frame it shows, so nothing on
  it can go stale. (`g` was considered and declined — it owns the `gg` prefix.)

- **`S` spotlights the paragraph.** Everything outside the block nearest the centre of the
  view dims; the measure stays put, positions stay put, only the paint changes. Purely
  presentation — layout never hears about it.

- **`A` reads to you.** Auto-read drifts the view down one row every 300 ms — two hundred
  rows a minute, brisk enough to feel like reading. Any deliberate scroll takes the wheel
  back immediately, `gg`/`G` included, and reaching the end stops it gently with a note.
  The heartbeat lives in the event loop; state stays pure.

- **Task lists are navigable and reportable, still never editable.** `X` jumps to the next
  GFM task item, wrapping, count-multiplied, saying which and whether it is ticked.
  `carrel --tasks FILE` prints every task as checkbox lines and exits — the file untouched.
  The info card carries the done-of-total count. Home-screen progress glyphs were tried on
  paper and left out: counting honestly means reading whole files, and a number read from
  the first 2 KB would be a lie with a font on it.

- **`carrel --render` styles a pipe.** The document as linear text with weight, slant,
  strike and real OSC 8 hyperlinks — for embedding carrel's rendering in another tool's
  output, the thing agents and build logs want. Never an SGR colour: a non-interactive pipe
  has no palette, and guessing one would fight whatever theme surrounds it. `NO_COLOR`
  reduces it to `--plain` exactly. Widths work like `--plain`, stdin included.

- **Places: the directories you keep coming back to are remembered.** Choosing a root in
  the directory picker now records it as a `place = …` line in the config, newest first,
  duplicates collapsing onto their newest visit, capped at eight so it stays a short menu
  rather than a history. The picker offers them ahead of the filesystem's own completions
  whenever the typed path is empty.

## 2026.8.22

- **Scrolling fast no longer eats or strands characters.** A line containing an emoji
  (`⚠️`, `✅` — anything written with a variation selector) could paint as `automatd` instead
  of `automated`, and drop stray letters elsewhere on the screen. ratatui's cell diff emits
  the column *underneath* such an emoji immediately after the emoji itself, and the crossterm
  backend only repositions the cursor when the next cell is not the previous one plus one —
  so in every terminal that gives the emoji its two columns (ghostty and foot both do) that
  write landed a column late, and every write after it in the same run followed, each
  overwriting its right-hand neighbour until the next reposition. It took a fast scroll to
  see because that is when whole rows change at once and the runs get long. carrel now
  declares the true width of those cells, which makes the diff skip the covered column and
  restores the reposition.

- **Every frame is sent as one synchronized update** (DEC mode 2026), so a terminal draws it
  whole or not at all instead of being free to show a half-applied one. Terminals that do not
  know the mode ignore it.

- **The man page documents every reader key again**, including how to page, follow a link,
  and go back — basics it had quietly never carried — and a test now fails the build if a
  key reaches the help overlay without reaching the man page.

- **The home list can show titles instead of file names** (`titles = true`): `title:` from
  frontmatter, else the document's first heading, else the file name as before. Only the
  rows actually on screen are read, and only their first 2 KB, so a folder of 100,000 notes
  costs the same as a folder of ten.
- **What links here** (`L`). Reading a note and want to know which other notes point at it?
  `L` lists them, with the line each link sits on; enter opens one. It understands both
  `[[wikilinks]]` and ordinary markdown links, resolves them the way the reader does, and a
  document that merely says the word is not a link. There is no index to go stale — it is a
  question asked when you ask it.
- **A stated position on remote documents: carrel will not fetch them.** Other readers will
  open a URL you hand them; carrel does not, and now says so in the README as a decision
  rather than leaving it as an absence. It depends on no HTTP client and no TLS library, so
  "it never fetches anything" is something you can check rather than something you have to
  take on trust. Piping covers the real need — `gh pr view 128 | carrel` — and keeps the
  fetch, and the credentials it uses, where you can see them.
- **The outline in the margin** (`outline_margin = true`). On a wide terminal the 90-column
  measure leaves empty space; the section tree can live there instead — every heading,
  indented by level, the ones you are inside lit, click any of them to jump. It folds away
  on a terminal without the columns to spare rather than squeezing the measure, and it is
  off unless you ask, so nothing moves on upgrade.
- **Continue reading.** Carrel has always remembered where you were in every document and
  never mentioned it. The home screen now opens with what you are part-way through — the
  file, how far in, and roughly how long is left — and `1`, `2`, `3` or a click picks one
  up. Documents you have finished, or opened and not read, are not offered: the band is an
  answer, not a history. Nothing appears until you have something to continue, so a first
  run looks exactly as it did.
- **Bookmarks.** `m` marks the place you are reading; `'` walks between marks, wrapping;
  a dot in the margin shows which blocks are marked. They are remembered between sessions
  and survive a resize — they are document positions, not screen positions — though not an
  edit to the file. **`m` used to toggle rendered diagrams and math; that moves to `r`**,
  which was always the better mnemonic for it.
- **`git show | carrel` reads like a document.** A pipe, or a `.diff`/`.patch` file, is
  recognised as a diff and laid out as one: a heading per commit and per file with its
  `+/−` counts, hunks as code, additions and removals coloured from your own theme's
  palette rather than a generic red and green. Because files become *sections*, everything
  carrel already does works on a diff — fold a file with `za`, collapse the changeset with
  `zM`, jump between files from the outline, search across all of it without the matches
  moving when you resize. `git config core.pager carrel` puts it in front of every git
  command that pages, and unknown pager flags are ignored rather than refused.
  A `.md` file is never read as a diff whatever it contains; `--diff` and `--no-diff`
  override the guess.

## 2026.8.21

- **Follow a document that is still being written.** `F` pins the view to the end of a
  growing pipe — an agent writing as it thinks, a build log, a `tail -f` — and any
  deliberate move away detaches it again. It starts **off**, even for a pipe: nothing moves
  under you unless you ask, and `G` on a still-growing document is the other way to ask.
  The footer says `following` while it does.
- **Copy a code block without touching the mouse.** `]` and `[` step between code blocks —
  a bar marks the one in focus — and `y` copies it, fence excluded. The most common thing
  anyone does with an answer from an agent is take the command out of it; that is now two
  keys rather than a careful drag.
- **Windows is not coming, and the roadmap says so now.** The port was scoped and costed
  months ago and has been listed as planned ever since. It is declined: there is no Windows
  machine on this project, so a Windows build could only ever be verified by CI, never by
  someone reading in a real terminal. Carrel is a Unix program — six targets, and that is
  the set.
- **`x^2^` and `H~2~O` now render as superscript and subscript.** The markdown parser only
  recognises `^…^` and `~…~` when they follow a space, so the spellings people actually
  write — attached to the word — stayed on screen as literal carets and tildes. Carrel now
  handles those itself, and the result is indistinguishable from the spaced form: the
  markers are consumed, the content is a script run, and search and selection see the same
  text you do. Deliberately narrow, because `~` and `^` are ordinary characters: the
  content must be short and unbroken, `~~strikethrough~~` is untouched, a `~/path` after a
  space is untouched, and URLs are skipped whole.
- **A URL inside a fenced code block is no longer turned into a link.** Bare `www.` addresses
  were being linkified everywhere, code samples included, where they came out styled as
  links and clickable in terminals that support it.
- **The directory picker is an input now.** `d` opens a box you type a path into, and it
  completes against the filesystem as you go — `~` expands, a trailing `/` lists a
  directory whole, a bare word completes against the one you are standing in, and the
  matches redraw on every keystroke. The old fixed menu of `~/Documents` and
  `~/Documents/GitHub` is gone: those were a guess, and they found nothing at all on a
  machine that keeps its files anywhere else. With nothing typed the picker offers the
  current directory and the top level of your home. `$HOME` itself is still never offered
  — scanning all of it descends into every cache and container on the machine — but you
  can type it. `Ctrl-J`/`Ctrl-K` (or `Ctrl-N`/`Ctrl-P`, or the arrows) move; `Esc` clears
  the path, then closes. The box grows downward from a fixed top edge, so the input row
  holds still while the match list changes under it.
- **`Ctrl-J` / `Ctrl-K` move anywhere typing owns the letters** — the directory picker, the
  name filter, file search, and the outline picker. Bare `j`/`k` have to reach the text in
  those modes (a path like `/home/jay` is untypeable otherwise), so the vim reflex gets the
  modifier rather than being sent to find the arrow keys.
- **Clicking a file no longer scrolls the list.** Scroll down, click something halfway up
  the screen, and the list used to yank itself so the clicked file sat on the very last
  row. The home screen has a real scroll offset now, and it moves only when the selection
  would leave the screen.
- **The home screen no longer changes what you have selected while it is scanning.** The
  cached list paints first and the live scan refines it; every batch that arrived re-sorted
  the list under a selection that was a bare row number, so a newly-found file appearing
  above your highlight quietly slid a *different* file under it — and pressing Enter at
  that moment opened something you never picked. The selection now holds onto its file and
  follows it wherever the sort puts it. Worst on a cold cache, a large tree, or a network
  mount, where the scan streams for longer.
- **Choosing a directory lands in the menu, not the filter.** It used to drop straight
  into filter mode, where the next keystroke silently hid files.

## 2026.8.20

- **Section folding.** `za` folds the section you're in behind its heading; `zM` folds
  everything — the document becomes its own table of contents — and `zR` opens it all
  back up. Clicking a heading toggles its fold too. A folded heading wears a dim `▸`
  and a trailing `…`; everything inside it, nested sections included, takes no rows.
  **A fold never hides anything from search**: matches inside folded sections still
  count, and jumping to one — or following a link, an outline entry, or a `#fragment` —
  unfolds its way there. Esc does not unfold; folds are deliberate.
- **A sticky heading breadcrumb.** Scroll deep into a long document and the enclosing
  sections stay pinned atop the page — `The Book ▸ Chapter One ▸ Detail` — with a rule
  under them, so "where am I" always has an answer. Too narrow a terminal drops the
  outermost sections first behind an ellipsis; the heading itself is never shown doubled
  when it is already the top visible line; documents with no headings never show a band
  at all. `B` toggles it live and the choice persists (`breadcrumb` in the config,
  default on).
- **Groundwork for the breadcrumb and section folding**: the core can now answer "which
  sections enclose this position" and "where does this section end" — derived from heading
  levels on demand, so both future features will agree on what a section is. No visible
  change yet.
- **Pipe into it.** `gh pr view | carrel`, `git show HEAD:README.md | carrel` — a piped
  document opens the reader, and it **streams**: a slow producer (an agent writing as it
  thinks) paints immediately, content appends as it arrives, and your reading position and
  search matches hold while it does, because positions never depend on the screen. The
  footer lamp says `streaming` until the pipe closes. `carrel -` forces stdin mode,
  `cmd | carrel - pattern` prints the match report, `carrel --plain - [W]` renders piped
  input as plain text, and piping *out* still yields plain text so pipelines pass through.
  Following a link out of a piped document and pressing `Ctrl-O` comes back to it, from
  memory — a pipe has no path to re-read.

- Packaging recipes stamped for 2026.8.17: the COPR spec, the AUR PKGBUILDs and
  `.SRCINFO`, with `carrel-bin` checksums filled from the real release artifacts —
  the first archives that ship the man page and completions.
- A picker test no longer fails when the build directory is deeper than the
  overlay is wide (found by the COPR builder's `/builddir/...` tree): the test
  asserted every painted path in full, where the painter's actual contract is
  to show as much of the path as fits. The test now pins that contract, long
  path included. The COPR spec carries the fix as a patch on the v2026.8.17
  tarball (release 2), to be dropped at the next release.
- **Install with Homebrew.** Every release now builds a Homebrew formula and ships
  it as `carrel.rb` alongside the binaries; it lands in
  [`VaHughes/homebrew-tap`](https://github.com/VaHughes/homebrew-tap):
  `brew install VaHughes/tap/carrel`, on macOS and Linux.
- **A nixpkgs package, prepared.** `contrib/packaging/carrel-package.nix` is the
  by-name package ready for a nixpkgs PR, minus the two hashes that need a machine
  with nix to compute.
- **README claims audited against the field.** Ten shipping terminal markdown
  readers were driven through the same resize-and-reflow search test carrel passes.
  One other reader keeps its matches intact, so "no shipping tool does this" was an
  overclaim and now reads "most readers lose or shift matches"; a stale star count
  became a hedge that won't age.

## 2026.8.17

- **A comfortable reading measure.** Prose now wraps at 90 columns and centres on the page
  instead of stretching across the whole terminal — past roughly ninety characters the eye
  loses its place on the return sweep. **Tables, code blocks, images and diagrams are
  unaffected** and still use the full width, so nothing that fits today starts wrapping or
  turning into cards. Terminals at or under 90 columns of text look exactly as they did.
  Configurable as `max_width` in the config file; `max_width = 0` turns it off.
- **The config file is documented** in the README for the first time, with all four keys.
- **Fedora packages.** `dnf copr enable vahughes/carrel && dnf install carrel` — Fedora 43 and
  44, x86_64 and aarch64, with the man page and shell completions installed.
- **Click a file on the home screen.** One click selects, a double click opens — the list
  looked clickable and silently wasn't. Clicking a search result works too, including its
  dimmed context line, and opens the file at the first match.
- **The directory picker is clickable too** — click to highlight, double click to choose.
  Clicking a file worked but the `d` overlay didn't, which was a gap the previous change
  created.
- **Time remaining.** The status bar now says how long is left to read alongside the
  percentage — an estimate at 200 words per minute, quiet under a minute and at the end.
- **Esc now clears search highlights.** After running a search and pressing Enter, Esc cleared
  the mouse selection and the selected link but left the match highlights on screen, with no
  way to get rid of them except running another search. It does not move you — accepting a
  search took you somewhere on purpose, so clearing the highlights is not an undo.

## 2026.8.16

- **Frontmatter renders as a card instead of a heading.** A file starting with
  `---` / `title: …` / `---` used to show an `<h2>` full of YAML — the first thing on
  screen for every Obsidian, Hugo, Jekyll, Zola and Quartz note. It now renders as a quiet
  metadata card with the keys aligned, and stays searchable. TOML (`+++`) too.
- **LaTeX math.** Display math (`$$…$$`) renders as box art — stacked fractions, roots with
  overbars, big operators with their limits, matrices inside stretched brackets. Inline math
  (`$…$`) renders in place, so `$E = mc^2$` reads as `E = mc²`. Anything too wide, or that
  will not parse, falls back to the LaTeX source rather than showing you a broken equation.
- **`m` now toggles math as well as diagrams** between rendered art and source.
- **Definition lists**, **superscript and subscript**, and **bare `www.` links** now render.
- **`carrel --version`** works. It used to exit 1 trying to open a file called `--version`.
- **A man page and shell completions** for bash, zsh and fish, in `contrib/`, installed by
  the AUR and RPM packaging.
- **A conformance suite** — `crates/carrel/tests/corpus/conformance.md` and its 15
  assertions — covering every construct carrel supports *and* every one it deliberately does
  not, so the README's claims are tests rather than promises.
- **A demo in the README** — the home screen, filtering to a file, and reading it. Recorded
  with [VHS](https://github.com/charmbracelet/vhs) from [`contrib/demo.tape`](contrib/demo.tape),
  so it can be re-rendered whenever the interface changes.
- **The README is explicit that the GUI does not exist yet.** "It ships in two forms" read as
  though both were available; carrel is a terminal application today, the GUI is planned and
  not written, and there is nothing GUI-shaped to download.
- **Corrected a stale status note** that called code blocks, tables and images "placeholders" —
  syntax highlighting, tables, images and mermaid diagrams have all shipped.

## 2026.8.12 — initial release

A terminal markdown reader, from scratch:

- **Search that survives reflow and terminal resize** — matches are byte offsets into the
  document, never screen positions, so nothing is lost when the window changes.
- **A home screen** that lists the markdown around you, newest first — type to filter, `/` to
  search inside every file, `d` to choose a directory.
- **Reading**: vim motions with counts, incremental search with smart case, an outline picker,
  links (OSC 8 hyperlinks, relative-link traversal with history, `[[wikilinks]]`), syntax
  highlighting, images (kitty protocol with half-block fallback), tables with an automatic
  card view when they're too wide, GFM alerts, footnotes, mermaid diagrams as Unicode box art.
- **17 themes**, cycled live with `T`, persisted. `NO_COLOR` honoured.
- **A contextual key-hint footer** that always answers "what can I press right now" — hide it
  with `H` or by clicking the lamp.
- **Mouse selection that copies clean text** — drag, double-click a word, triple-click a block;
  no quote bars or markers in what lands on your clipboard.
- **Live reload**, silent reading-position resume, a `--plain` mode for pipes and screen
  readers, and a scrollbar you can grab.
