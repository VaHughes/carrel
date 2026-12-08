//! Home-screen state: what was found, what is showing, what is selected.
//!
//! NO RATATUI — `scripts/check-discipline.sh` rule 6. Every behaviour here is a
//! pure function over a `Vec<Entry>`, so the tests never touch a disk.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::scan::Entry;

/// Width of the lamp splash, and the smallest terminal that gets it.
///
/// These live here rather than in `render.rs` because the *geometry* they
/// decide is shared: paint draws the list under the banner, and hit-testing
/// has to know where that list starts. See [`list_geometry`].
pub const SPLASH_W: u16 = 19;
pub const BANNER_MIN_COLS: u16 = SPLASH_W + 6;
pub const BANNER_MIN_ROWS: u16 = 17;

/// Header decoration gives way to file rows in a short window.
#[must_use]
pub const fn header_rows(cols: u16, rows: u16) -> u16 {
    if cols >= BANNER_MIN_COLS && rows >= BANNER_MIN_ROWS {
        7
    } else if rows >= 6 {
        1
    } else {
        0
    }
}

/// Resume shortcuts remain available by number when their band is hidden.
#[must_use]
pub const fn visible_resume(cols: u16, rows: u16, resume: u16) -> u16 {
    if cols >= 32 && rows >= 12 { resume } else { 0 }
}

/// The file list's `(top row, height)` inside a terminal of this size.
///
/// **The ONE derivation of the home screen's list geometry.** `render.rs`
/// builds its `Rect` from this and [`Home::row_at`] inverts it; if either ever
/// computes the offsets itself, clicks land on the wrong file and no frame
/// test can tell — the same trap `App::text_x` exists to close on the reader
/// side.
///
/// Above the list: the banner (or a one-line wordmark on a small terminal)
/// and the active-root line. Below it: the status row, plus the lamplight
/// hint row while it shows.
#[must_use]
pub const fn list_geometry(cols: u16, rows: u16, hints: bool, resume: u16) -> (u16, u16) {
    // Banner: lamp row, 3 shade rows, desk, then the tagline and a blank.
    // Small terminal: just the wordmark. Both are followed by the root line.
    let header = header_rows(cols, rows);
    let top = header + 1 + resume_band(visible_resume(cols, rows, resume));
    let chrome = if crate::app::App::show_hints(rows, hints) {
        2
    } else {
        1
    };
    let bottom = rows.saturating_sub(chrome);
    (top, bottom.saturating_sub(top))
}

/// Rows the continue-reading band costs: a label, its entries, and a blank.
/// Zero when there is nothing to resume, so a first run looks exactly as it
/// always has.
#[must_use]
pub const fn resume_band(resume: u16) -> u16 {
    if resume == 0 { 0 } else { resume + 2 }
}

/// The most directory rows the picker will show at once.
pub const PICKER_ROWS: u16 = 12;

/// The directory picker overlay's box: `(x, y, width, height)`.
///
/// Same contract as [`list_geometry`] and for the same reason — paint places
/// the box, and [`Home::picker_row_at`] has to invert exactly that placement
/// to turn a click into a directory.
///
/// **The box grows downward from a fixed top edge.** `y` is computed from the
/// box's FULL height, not its current one, so the title and input rows sit
/// still while the match list grows and shrinks underneath them — every
/// letter typed changes the match count, and a centred box of varying height
/// would walk the input row up and down under the cursor. Anchoring the top
/// instead of the middle is what lets the height follow the matches at all,
/// so a two-match list is a small box rather than a mostly-empty one.
///
/// `screen_rows` is the height a pane may use — [`crate::app::App::pane_rows_of`],
/// which keeps the status row and the footer (`≡`, the lamp) clear — not
/// the terminal's. Paint and every inverse must pass the same.
#[must_use]
pub const fn picker_geometry(cols: u16, screen_rows: u16, entries: u16) -> (u16, u16, u16, u16) {
    let width = if cols < 60 || screen_rows < 16 {
        cols
    } else {
        clamp_u16(cols.saturating_sub(8), 10, 60)
    };
    let full = min_u16(PICKER_ROWS + 3, screen_rows);
    // At least one entry row, so "no directory matches" has somewhere to go.
    let wanted = if entries == 0 { 1 } else { entries };
    let height = min_u16(wanted.saturating_add(3), full);
    let x = (cols.saturating_sub(width)) / 2;
    let y = (screen_rows.saturating_sub(full)) / 2;
    (x, y, width, height)
}

/// How many directory rows fit in a picker box of this height.
///
/// The box is title · input · entries · a trailing blank, so the entries
/// start at `y + 2` and there are `height - 3` of them. A long match list
/// scrolls inside that window rather than growing the box.
#[must_use]
pub const fn picker_visible(height: u16) -> u16 {
    height.saturating_sub(3)
}

/// The first visible index of a `height`-row window over `len` items.
///
/// **The whole scroll model of the home screen, and it is deliberately not a
/// function of the selection alone.** The old rule was
/// `first = selected - (height - 1)`, which pins the selection to the BOTTOM
/// row the moment the list is taller than the window — so clicking a file
/// halfway down yanked the list until that file sat on the last row. Here the
/// stored offset is honoured and only nudged when the selection would fall
/// outside it, which is what makes a click scroll nothing.
///
/// Paint and hit-testing both call this, so a stale offset (a resize, a batch
/// of scan results) can never make them disagree.
#[must_use]
pub fn window_first(top: usize, selected: usize, len: usize, height: usize) -> usize {
    if height == 0 || len == 0 {
        return 0;
    }
    let mut t = top.min(len.saturating_sub(height));
    if selected < t {
        t = selected;
    } else if selected >= t + height {
        t = selected + 1 - height;
    }
    t
}

const fn min_u16(a: u16, b: u16) -> u16 {
    if a < b { a } else { b }
}

const fn clamp_u16(v: u16, lo: u16, hi: u16) -> u16 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Telescope's model: the screen opens filtering, `Esc` drops to vim keys.
///
/// A picker has to behave like a picker — typing filters — and a vim user
/// pressing `Esc` has to find vim.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum HomeMode {
    Filter,
    Normal,
    Picker,
    /// Content search across every scanned file — wave E, Q9. Typing edits
    /// the query; the list shows matching FILES with counts and a context
    /// line; Enter opens at the first match.
    Search,
}

/// One "continue reading" row: a document you were part-way through.
#[derive(Clone, Debug)]
pub struct Resume {
    pub path: PathBuf,
    /// What the status bar would have said, carried in the state file so a
    /// list of these costs no file reads.
    pub percent: u16,
    pub minutes_left: Option<usize>,
}

/// How many documents the continue list offers. A reading desk shows what
/// you are in the middle of, not a history.
pub const RESUME_ROWS: usize = 3;

/// How many read titles [`Home::titles`] holds before it is dropped whole.
///
/// Generous on purpose: it is a bound, not a working set. Fourteen rows are
/// painted at a time, so anything above a few hundred already means the cache
/// never costs a re-read in practice, and 4096 short strings is a rounding
/// error next to the index this screen is listing.
pub const TITLE_CACHE_CAP: usize = 4096;

/// A continue row for a remembered position, or `None` if it is not one.
///
/// **A document at 0% was opened and not read; at 100% it is finished.**
/// Neither is something to continue, and offering them would make the list
/// a history rather than an answer. The bounds are 1%–99%.
///
/// Pure so the rule is testable: the caller does the `is_file` check, which
/// is the only part that needs a disk.
#[must_use]
pub fn resume_from(path: PathBuf, permille: Option<u16>, words: Option<u32>) -> Option<Resume> {
    let permille = permille?;
    if !(10..=990).contains(&permille) {
        return None;
    }
    let left = f64::from(words.unwrap_or(0)) * (1.0 - f64::from(permille) / 1000.0)
        / f64::from(u32::try_from(crate::app::READING_WPM).unwrap_or(200));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let minutes = left.round() as usize;
    Some(Resume {
        path,
        percent: permille / 10,
        minutes_left: (minutes >= 1).then_some(minutes),
    })
}

/// How the file list is ordered when nothing is typed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// Most recently written first. What an agent just wrote is on top.
    #[default]
    Newest,
    /// By path, so a folder's documents sit together, in order.
    Name,
    /// What you were reading most recently first; the unread after, newest
    /// first.
    Read,
}

impl Sort {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Newest => Self::Name,
            Self::Name => Self::Read,
            Self::Read => Self::Newest,
        }
    }

    /// The word in the config file, and in the note that names the order.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Name => "name",
            Self::Read => "read",
        }
    }

    /// How a reader would say it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Newest => "newest first",
            Self::Name => "by name",
            Self::Read => "recently read first",
        }
    }

    #[must_use]
    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "newest" => Some(Self::Newest),
            "name" => Some(Self::Name),
            "read" => Some(Self::Read),
            _ => None,
        }
    }
}

/// What the state file remembers about one document, as the list shows it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// How far in, in permille.
    pub permille: u16,
    /// 0 for the document read most recently, counting up from there.
    pub rank: u32,
}

/// How long ago `then` was, the way a person says it.
///
/// Coarse on purpose: "3 h ago" is the question answered, and a clock that
/// ticked every second would repaint a list nobody is reading. A time in the
/// future — a clock that was wrong, a file copied from another machine — is
/// "just now" rather than a negative number.
#[must_use]
pub fn ago(now: std::time::SystemTime, then: std::time::SystemTime) -> String {
    let secs = now.duration_since(then).map_or(0, |d| d.as_secs());
    let (n, unit) = match secs {
        0..=59 => return "just now".to_string(),
        60..=3_599 => (secs / 60, "min"),
        3_600..=86_399 => (secs / 3_600, "h"),
        86_400..=604_799 => (secs / 86_400, "d"),
        604_800..=2_629_799 => (secs / 604_800, "wk"),
        2_629_800..=31_557_599 => (secs / 2_629_800, "mo"),
        _ => (secs / 31_557_600, "y"),
    };
    format!("{n} {unit} ago")
}

/// How far through a document the reader is, for a list row: `42%`, `read`
/// for one finished, nothing for one not started.
#[must_use]
pub fn progress_label(permille: u16) -> &'static str {
    // Static strings, so a list of thousands of rows allocates nothing here.
    const PCT: [&str; 99] = [
        "1%", "2%", "3%", "4%", "5%", "6%", "7%", "8%", "9%", "10%", "11%", "12%", "13%", "14%",
        "15%", "16%", "17%", "18%", "19%", "20%", "21%", "22%", "23%", "24%", "25%", "26%", "27%",
        "28%", "29%", "30%", "31%", "32%", "33%", "34%", "35%", "36%", "37%", "38%", "39%", "40%",
        "41%", "42%", "43%", "44%", "45%", "46%", "47%", "48%", "49%", "50%", "51%", "52%", "53%",
        "54%", "55%", "56%", "57%", "58%", "59%", "60%", "61%", "62%", "63%", "64%", "65%", "66%",
        "67%", "68%", "69%", "70%", "71%", "72%", "73%", "74%", "75%", "76%", "77%", "78%", "79%",
        "80%", "81%", "82%", "83%", "84%", "85%", "86%", "87%", "88%", "89%", "90%", "91%", "92%",
        "93%", "94%", "95%", "96%", "97%", "98%", "99%",
    ];
    match permille {
        0..=9 => "",
        990.. => "read",
        p => PCT[usize::from(p / 10) - 1],
    }
}

/// The least width at which a list row also says when and how far.
pub const META_MIN_COLS: u16 = 50;
/// The cells the two right-hand columns take: progress, a gap, the time.
pub const META_W: u16 = 4 + 2 + 10;

/// The least width at which the list shares the screen with a preview.
pub const PREVIEW_MIN_COLS: u16 = 100;

/// Where the file list ends and the preview begins: `(list width, preview
/// x, preview width)`, or `None` when the window is too narrow for both.
///
/// **One derivation**, like [`list_geometry`]: the painter draws both halves
/// from it and the pointer asks it which half a column is in.
#[must_use]
pub const fn preview_split(cols: u16, wanted: bool) -> Option<(u16, u16, u16)> {
    if !wanted || cols < PREVIEW_MIN_COLS {
        return None;
    }
    // Two fifths for the list, and never less than a name with its two
    // columns beside it (`META_MIN_COLS`, and room to spare).
    let list = if cols * 2 / 5 < 56 { 56 } else { cols * 2 / 5 };
    Some((list, list + 2, cols - list - 3))
}

/// A preview's text as rows `width` cells wide: the document's own plain
/// rendering — headings, lists and paragraphs laid out, no markup — so it
/// reads like the page it is the top of.
#[must_use]
pub fn preview_lines(text: &str, width: u16) -> Vec<String> {
    let doc = carrel_core::Document::parse(text);
    crate::plain::render(&doc, width.max(8))
        .lines()
        .map(str::to_string)
        .collect()
}

/// The head of the selected document, read off the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub path: PathBuf,
    pub mtime: std::time::SystemTime,
    /// The first few kilobytes, as text. `None` when it could not be read.
    pub text: Option<String>,
    /// Rendered for [`Self::width`] cells; rebuilt when the pane's width
    /// changes.
    pub lines: Vec<String>,
    pub width: u16,
}

/// The library browser overlay: where you are, where you can go, and a
/// filter that narrows it.
///
/// The dialog opens ON the home screen's root — its parent, itself, its
/// children and the remembered places — so it is browsable before a single
/// keystroke. Typing filters the rows fuzzily; a filter containing `/` (or
/// starting with `~`) is read as a path prefix instead, the shell idiom, so
/// an absolute path still types straight in.
#[derive(Clone, Debug, Default)]
pub struct Picker {
    /// Directories currently offered, freshly listed from disk.
    pub roots: Vec<PathBuf>,
    pub selected: usize,
    /// The fuzzy filter. Empty means "offer the neighbourhood".
    pub typed: String,
    /// First visible row of `roots`; see [`window_first`].
    pub top: usize,
    /// The directory whose children are listed. `Tab`/`→` moves it into the
    /// highlight, `←` (and `Backspace` on an empty filter) to its parent.
    /// Empty until the dialog opens, which points it at the home root.
    pub browsing: PathBuf,
}

// Independent on/off facts about one screen — a scan running, a search
// finished, two display preferences. An enum would invent states that
// cannot occur, which is `App`'s reasoning for the same allowance.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct Home {
    /// Favourite roots (`place = …` config lines), newest first. Offered
    /// by the picker ahead of the filesystem's guesses.
    pub places: Vec<PathBuf>,
    pub root: PathBuf,
    /// Newest-modified first, always.
    pub entries: Vec<Entry>,
    /// Indices into `entries` that match `filter`.
    pub filtered: Vec<usize>,
    pub filter: String,
    /// Index into `filtered`.
    pub selected: usize,
    /// First visible index of `filtered`. A real scroll offset, so a click
    /// selects without moving the list under the pointer; see [`window_first`].
    pub top: usize,
    pub mode: HomeMode,
    pub picker: Picker,
    pub scanning: bool,
    pub unreadable: usize,
    /// A one-line note for the status bar, e.g. a vanished saved root.
    pub note: Option<String>,
    /// Titles read from the head of a file, keyed by `(path, mtime)`.
    ///
    /// **Filled lazily for the rows actually painted.** Reading 110k file
    /// heads to fill fourteen rows is not affordable. The mtime is part of the
    /// key so an edited file re-reads — which is also why the map needs
    /// [`TITLE_CACHE_CAP`]: every edit adds a key rather than replacing one.
    ///
    /// **Filling it blocks the frame, and "reading fourteen is free" was not
    /// true where it mattered.** `main.rs::fill_titles` runs up to fourteen
    /// `File::open` + `read` calls on the UI thread *before every frame*, so
    /// the claim held exactly as far as the warm page cache did — and this
    /// module's own header says in bold that cold caches, spinning disks and
    /// network mounts are not measured. On an NFS or sshfs vault, holding `j`
    /// down is fourteen cold round-trips per frame, every frame. The honest
    /// fix is to read them off the UI thread, the way the walk and the grep
    /// already are; the cap here is the half that lives in the state layer.
    pub titles: HashMap<(PathBuf, std::time::SystemTime), Option<String>>,
    /// Show frontmatter titles instead of file names (config `titles`).
    pub show_titles: bool,
    /// Documents with a remembered reading position, most recent first.
    ///
    /// Injected by `main.rs` exactly as the config dir is — the state layer
    /// is never reached from library code, because a test once wrote into
    /// the developer's real config doing precisely that.
    pub resume: Vec<Resume>,
    /// The content-search query ([`HomeMode::Search`]).
    pub query: String,
    /// Streamed results for `query`. The event loop owns the generation
    /// bookkeeping; only current-generation hits land here.
    pub hits: Vec<crate::grep::Hit>,
    /// Selection into `hits`.
    pub hit_selected: usize,
    /// First visible hit. The `hits` twin of [`Self::top`].
    pub hit_top: usize,
    /// The background grep finished (footer honesty: "searching…" vs count).
    pub grep_done: bool,
    /// The grep stopped at its cap ([`crate::grep::MAX_HITS`]) with files
    /// left unread: the count says `first 500`, never a bare `500`.
    pub grep_capped: bool,
    /// The order of the list when nothing is typed (config `sort`).
    pub sort: Sort,
    /// What the state file remembers, by path as the walk spells it.
    /// Injected by `main.rs`, as [`Self::resume`] is, and for its reason.
    pub reading: HashMap<PathBuf, Reading>,
    /// Show the selected document's head beside the list on a wide window
    /// (config `preview`).
    pub show_preview: bool,
    /// The preview that has arrived, if one has.
    pub preview: Option<Preview>,
    /// Paths the live walk has reported. Lets `finish_scan` drop cache entries
    /// the walk did not rediscover.
    seen: HashSet<PathBuf>,
}

impl Home {
    /// `cached` is painted immediately; the live walk then refines it.
    #[must_use]
    pub fn new(root: PathBuf, cached: Vec<Entry>) -> Self {
        let mut entries = cached;
        entries.sort_by_key(|e| std::cmp::Reverse(e.mtime));
        let mut h = Self {
            places: Vec::new(),
            root,
            entries,
            filtered: Vec::new(),
            filter: String::new(),
            selected: 0,
            top: 0,
            // The menu greets you; `i` starts filtering (maintainer call,
            // 2026-08-11 — the hints line is the menu, so open on it).
            mode: HomeMode::Normal,
            picker: Picker::default(),
            scanning: true,
            unreadable: 0,
            note: None,
            titles: HashMap::new(),
            show_titles: false,
            resume: Vec::new(),
            query: String::new(),
            hits: Vec::new(),
            hit_selected: 0,
            hit_top: 0,
            grep_done: false,
            grep_capped: false,
            sort: Sort::Newest,
            reading: HashMap::new(),
            show_preview: true,
            preview: None,
            seen: HashSet::new(),
        };
        h.refilter();
        h
    }

    /// One entry from the live walk. Test convenience — the event loop drains
    /// into [`Self::push_many`], which reconciles a whole batch in one pass.
    pub fn push(&mut self, e: Entry) -> bool {
        self.push_many(vec![e])
    }

    /// Reconcile a batch of walk results in one pass.
    ///
    /// Two distinct jobs here, easily confused:
    ///
    /// - `seen` records that the WALK found these paths, which is what
    ///   [`Self::finish_scan`] uses to drop cache entries that no longer
    ///   exist. Re-reported paths are no-ops.
    /// - replacing an entry already showing from the cache lets the walk's
    ///   fresher mtime win. Without it, every cached file would appear twice.
    ///
    /// One retain + one sort + one refilter per batch, **not per entry** — the
    /// per-entry version was O(N²) across a scan and froze the home screen for
    /// the documented 68,775-file case the async design exists to serve.
    ///
    /// And **an entry already held with the same mtime is not fresh at all**.
    /// A rescan ([`Self::begin_rescan`]) re-reports every file in the tree; if
    /// each one cost a sort and a fuzzy refilter over the whole list, a home
    /// screen sitting idle over a large tree would burn a core. Re-reports
    /// that changed nothing cost one pass and stop there.
    ///
    /// Returns whether the list actually moved — the event loop writes the
    /// index cache back only when it did.
    pub fn push_many(&mut self, batch: Vec<Entry>) -> bool {
        let mut fresh: Vec<Entry> = Vec::with_capacity(batch.len());
        for e in batch {
            if self.seen.insert(e.path.clone()) {
                fresh.push(e);
            }
        }
        if fresh.is_empty() {
            return false;
        }
        // Paths already listed with exactly this mtime. Keyed off `entries`,
        // so the borrow of `fresh` ends with the inner map and `retain` below
        // is free to take it mutably.
        let unchanged: HashSet<&Path> = {
            let reported: HashMap<&Path, std::time::SystemTime> =
                fresh.iter().map(|e| (e.path.as_path(), e.mtime)).collect();
            self.entries
                .iter()
                .filter(|e| reported.get(e.path.as_path()) == Some(&e.mtime))
                .map(|e| e.path.as_path())
                .collect()
        };
        fresh.retain(|e| !unchanged.contains(e.path.as_path()));
        if fresh.is_empty() {
            return false;
        }
        // Captured BEFORE `entries` moves, because the anchor is read through
        // `filtered`, whose indices the sort below invalidates.
        let anchor = self.selection_anchor();
        let replacing: HashSet<&PathBuf> = fresh.iter().map(|e| &e.path).collect();
        self.entries.retain(|e| !replacing.contains(&e.path));
        self.entries.extend(fresh);
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.mtime));
        self.refilter();
        self.restore_selection(anchor.as_deref());
        true
    }

    /// The file the selection is on, to be put back after the list moves.
    ///
    /// **The selection is an index, and the list re-sorts under it.** Every
    /// batch from the live walk sorts `entries` newest-first, so a file
    /// arriving above the highlight used to slide a different file under it —
    /// and pressing Enter as a batch landed opened something the user never
    /// chose. Same fix in shape as the reader's: anchor to a stable identity
    /// (here the path), derive the position again afterwards.
    fn selection_anchor(&self) -> Option<PathBuf> {
        self.selected_path().map(Path::to_path_buf)
    }

    /// Put the selection back on `anchor`, if that file is still listed.
    ///
    /// If it is not — `finish_scan` dropped it, or a filter hides it — the
    /// clamp `refilter` already applied stands. There is nothing better to
    /// do than leave the highlight where the list is shortest.
    fn restore_selection(&mut self, anchor: Option<&Path>) {
        let Some(path) = anchor else { return };
        if let Some(i) = self
            .filtered
            .iter()
            .position(|&e| self.entries[e].path == path)
        {
            self.selected = i;
        }
    }

    /// The walk died before finishing. Keep everything — the cached entries
    /// are still the best available answer — and say so.
    pub fn abort_scan(&mut self) {
        self.scanning = false;
        self.note = Some("scan interrupted — showing the cached list".into());
    }

    /// The walk finished. Anything it did not rediscover is gone from disk.
    ///
    /// Returns whether the list moved, like [`Self::push_many`].
    pub fn finish_scan(&mut self, unreadable: usize) -> bool {
        let anchor = self.selection_anchor();
        let seen = std::mem::take(&mut self.seen);
        let before = self.entries.len();
        self.entries.retain(|e| seen.contains(&e.path));
        self.seen = seen;
        self.scanning = false;
        self.unreadable = unreadable;
        // Nothing dropped and nothing added means `filtered` already describes
        // `entries` exactly. Same reason as `push_many`: a rescan that found
        // no change must cost no fuzzy pass over the whole list.
        if self.entries.len() == before {
            return false;
        }
        self.refilter();
        self.restore_selection(anchor.as_deref());
        true
    }

    /// Walk the same root again, quietly, to pick up files created since.
    ///
    /// `seen` must be cleared: it is what [`Self::finish_scan`] retains
    /// against, so carrying the previous walk's set forward would make a
    /// deleted file immortal and would mask every changed mtime as a
    /// duplicate. Nothing else is touched — the list on screen stays exactly
    /// as it is until the walk has something to say about it, and `scanning`
    /// stays false so the status bar does not blink `⟳ scanning…` on a timer.
    pub fn begin_rescan(&mut self) {
        self.seen.clear();
    }

    /// Rebuild `filtered` and clamp `selected` so it can never dangle.
    ///
    /// An empty filter is every entry, in the scan's own newest-first order.
    /// A typed filter ranks fuzzily instead — best match first, ties keeping
    /// that same mtime order, because a stable sort never reorders equals.
    pub fn refilter(&mut self) {
        let needle = self.filter.trim().to_lowercase();
        let base = self.ordered();
        if needle.is_empty() {
            self.filtered = base;
        } else {
            let mut scored: Vec<(i32, usize)> = base
                .into_iter()
                .filter_map(|i| {
                    // Score what the row shows: the path under the root. The
                    // absolute path let the root's own letters match every
                    // entry, so `alp` narrowed nothing.
                    let path = &self.entries[i].path;
                    let shown = path.strip_prefix(&self.root).unwrap_or(path);
                    crate::fuzzy::score(&shown.to_string_lossy(), &needle).map(|s| (s, i))
                })
                .collect();
            scored.sort_by_key(|&(rank, _)| std::cmp::Reverse(rank));
            self.filtered = scored.into_iter().map(|(_, i)| i).collect();
        }
        self.selected = self.selected.min(self.filtered.len().saturating_sub(1));
        self.top = self.top.min(self.filtered.len().saturating_sub(1));
    }

    /// Every entry's index, in the order [`Self::sort`] asks for.
    ///
    /// `entries` itself stays newest-first always — the walk's reconciliation
    /// depends on it — so an order is a permutation over it, never a re-sort
    /// of it. Each sort is stable over that base, which is what "the unread
    /// after, newest first" means without saying it twice.
    fn ordered(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        match self.sort {
            Sort::Newest => {}
            Sort::Name => {
                order
                    .sort_by_cached_key(|&i| self.entries[i].path.to_string_lossy().to_lowercase());
            }
            Sort::Read => order.sort_by_key(|&i| {
                self.reading
                    .get(&self.entries[i].path)
                    .map_or(u32::MAX, |r| r.rank)
            }),
        }
        order
    }

    /// Step to the next order, keeping the selection on the same file.
    /// Take a fresh account of what has been read, keeping the highlight on
    /// its file. Under [`Sort::Read`] this reorders the list — coming back
    /// from a document moves that document to the top — and a highlight
    /// kept by row number was left on whichever file slid into its place,
    /// so Enter opened something the reader never chose.
    pub fn set_reading(&mut self, reading: HashMap<PathBuf, Reading>) {
        let anchor = self.selection_anchor();
        self.reading = reading;
        self.refilter();
        self.restore_selection(anchor.as_deref());
    }

    pub fn cycle_sort(&mut self) {
        let anchor = self.selected_path().map(Path::to_path_buf);
        self.sort = self.sort.next();
        self.refilter();
        if let Some(path) = anchor
            && let Some(at) = self
                .filtered
                .iter()
                .position(|&i| self.entries[i].path == path)
        {
            self.selected = at;
        }
    }

    /// The entry the preview should be showing, if the preview is showing:
    /// `(path, mtime)`.
    #[must_use]
    pub fn preview_wanted(&self, cols: u16) -> Option<(PathBuf, std::time::SystemTime)> {
        preview_split(cols, self.show_preview)?;
        if !matches!(self.mode, HomeMode::Normal | HomeMode::Filter) {
            return None;
        }
        let e = self.entries.get(*self.filtered.get(self.selected)?)?;
        Some((e.path.clone(), e.mtime))
    }

    /// Nudge the scroll offsets so the selection is on screen, and no further.
    ///
    /// Called once per update with the real list height, which is why
    /// `home_update` is wrapped rather than each arm doing it — an arm that
    /// forgot would leave the selection off screen with no way to tell.
    pub fn clamp_scroll(&mut self, height: usize) {
        if self.mode == HomeMode::Search {
            let visible = (height / HIT_ROWS).max(1);
            self.hit_top = window_first(self.hit_top, self.hit_selected, self.hits.len(), visible);
        } else {
            self.top = window_first(self.top, self.selected, self.filtered.len(), height);
        }
    }

    /// The picker's `(box, first visible entry, visible count)`.
    ///
    /// **The one derivation**, exactly as [`list_geometry`] is for the list:
    /// paint draws from it and [`Self::picker_row_at`] inverts it.
    #[must_use]
    pub fn picker_view(&self, cols: u16, screen_rows: u16) -> ((u16, u16, u16, u16), usize, usize) {
        let entries = u16::try_from(self.picker.roots.len()).unwrap_or(u16::MAX);
        let g = picker_geometry(cols, screen_rows, entries);
        let visible = usize::from(picker_visible(g.3));
        let first = window_first(
            self.picker.top,
            self.picker.selected,
            self.picker.roots.len(),
            visible,
        );
        (g, first, visible)
    }

    /// The picker's twin of [`Self::clamp_scroll`].
    pub fn clamp_picker_scroll(&mut self, cols: u16, screen_rows: u16) {
        let (_, first, _) = self.picker_view(cols, screen_rows);
        self.picker.top = first;
    }

    /// The label for an entry: its title if we have one and titles are
    /// wanted, else its path relative to the root.
    ///
    /// Reading happens in `main.rs` (the state layer does no I/O); this only
    /// consults what was cached.
    #[must_use]
    pub fn label_for(&self, e: &Entry) -> String {
        if self.show_titles
            && let Some(Some(t)) = self.titles.get(&(e.path.clone(), e.mtime))
        {
            return t.clone();
        }
        e.path
            .strip_prefix(&self.root)
            .unwrap_or(&e.path)
            .display()
            .to_string()
    }

    /// Remember titles just read, dropping the lot first if the map has grown
    /// past [`TITLE_CACHE_CAP`].
    ///
    /// **The whole cache is cleared rather than an LRU evicted**, and for a
    /// fourteen-row screen that is the right shape: the next frame re-reads
    /// only the rows it is painting, so the cost of being wrong is fourteen
    /// file heads once, and an LRU here would be more bookkeeping than the
    /// thing it manages. A batch bigger than the cap is still stored whole —
    /// it is exactly what the frame about to be painted needs.
    ///
    /// Callers must come through here rather than reaching for `titles`
    /// directly, or the cap is not a cap.
    pub fn cache_titles(
        &mut self,
        read: impl IntoIterator<Item = ((PathBuf, std::time::SystemTime), Option<String>)>,
    ) {
        if self.titles.len() >= TITLE_CACHE_CAP {
            self.titles.clear();
        }
        self.titles.extend(read);
    }

    /// The entries currently painted, whose titles are worth reading.
    #[must_use]
    pub fn visible_entries(&self, cols: u16, rows: u16, hints: bool) -> Vec<Entry> {
        if !self.show_titles {
            return Vec::new();
        }
        let (_, height) = list_geometry(cols, rows, hints, self.resume_shown());
        let h = usize::from(height);
        let first = window_first(self.top, self.selected, self.filtered.len(), h);
        self.filtered
            .iter()
            .skip(first)
            .take(h)
            .filter_map(|&i| self.entries.get(i))
            .filter(|e| !self.titles.contains_key(&(e.path.clone(), e.mtime)))
            .cloned()
            .collect()
    }

    /// How many continue-reading rows this screen shows.
    #[must_use]
    pub fn resume_shown(&self) -> u16 {
        u16::try_from(self.resume.len().min(RESUME_ROWS)).unwrap_or(0)
    }

    /// Which continue-reading row the pointer is over.
    ///
    /// The band sits between the root line and the file list; its rows are
    /// numbered on screen, so a click and the number key reach the same
    /// document.
    #[must_use]
    pub fn resume_row_at(&self, row: u16, cols: u16, rows: u16) -> Option<usize> {
        let shown = visible_resume(cols, rows, self.resume_shown());
        if shown == 0 {
            return None;
        }
        let header = header_rows(cols, rows);
        // header, the root line, then the band's own label row.
        let first = header + 2;
        if row < first || row >= first + shown {
            return None;
        }
        Some(usize::from(row - first))
    }

    /// Which list index the pointer is over, or `None` off the list.
    ///
    /// **The inverse of the paint**, and it must stay that way: both this and
    /// `render.rs` take their window from [`list_geometry`], because a hit-test
    /// that re-derives the geometry drifts from the paint and every click lands
    /// on the wrong row — a failure no frame test can see.
    ///
    /// In [`HomeMode::Search`] a hit occupies TWO rows (the name and its dimmed
    /// context line), so a click on either one selects that hit.
    #[must_use]
    pub fn row_at(&self, row: u16, cols: u16, rows: u16, hints: bool) -> Option<usize> {
        let (top, height) = list_geometry(cols, rows, hints, self.resume_shown());
        if height == 0 || row < top || row >= top.saturating_add(height) {
            return None;
        }
        let offset = usize::from(row - top);
        let h = usize::from(height);
        if self.mode == HomeMode::Search {
            let visible = (h / HIT_ROWS).max(1);
            let first = window_first(self.hit_top, self.hit_selected, self.hits.len(), visible);
            let i = first + offset / HIT_ROWS;
            (i < self.hits.len()).then_some(i)
        } else {
            let first = window_first(self.top, self.selected, self.filtered.len(), h);
            let i = first + offset;
            (i < self.filtered.len()).then_some(i)
        }
    }

    /// How many directories the picker is offering.
    #[must_use]
    pub fn picker_entries(&self) -> usize {
        self.picker.roots.len()
    }

    /// Which picker entry the pointer is over, or `None` off the entry rows.
    ///
    /// The inverse of [`Self::picker_view`], which paint also uses. Neither
    /// the title row nor the input row is an entry — and neither is the
    /// button row along the bottom, which reaches `update` as its own
    /// registered targets instead.
    #[must_use]
    pub fn picker_row_at(&self, col: u16, row: u16, cols: u16, screen_rows: u16) -> Option<usize> {
        let ((bx, by, width, _), first, visible) = self.picker_view(cols, screen_rows);
        if col < bx || col >= bx.saturating_add(width) {
            return None;
        }
        // Row `by` is the title and `by + 1` the input; entries start below.
        let top = by.saturating_add(2);
        let vis = u16::try_from(visible).unwrap_or(u16::MAX);
        if row < top || row >= top.saturating_add(vis) {
            return None;
        }
        let i = first + usize::from(row - top);
        (i < self.picker.roots.len()).then_some(i)
    }

    /// Whether a cell is inside the picker's box: clicks there belong to the
    /// dialog (a row, a button, or swallowed chrome) while clicks outside it
    /// back out of the dialog entirely.
    #[must_use]
    pub fn picker_contains(&self, col: u16, row: u16, cols: u16, screen_rows: u16) -> bool {
        let ((bx, by, width, height), _, _) = self.picker_view(cols, screen_rows);
        col >= bx && col < bx.saturating_add(width) && row >= by && row < by.saturating_add(height)
    }

    /// Re-list the picker's rows from its browsing directory and filter.
    ///
    /// The highlight parks on "here" while nothing is typed — Enter alone
    /// then reads where you already are — and on the top match once a filter
    /// narrows the list.
    pub fn relist_picker(&mut self) {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let browsing = self.picker.browsing.clone();
        self.picker.roots = picker_contents_in(
            &browsing,
            &self.picker.typed,
            &self.places,
            home_dir().as_deref(),
            &cwd,
        );
        self.picker.selected = if self.picker.typed.trim().is_empty() {
            self.picker
                .roots
                .iter()
                .position(|r| r == &browsing)
                .unwrap_or(0)
        } else {
            0
        };
        self.picker.top = 0;
    }

    /// Drill into the highlighted directory without committing to it: the
    /// dialog stays up and lists what is inside. `false` when the highlight
    /// is not a directory (a vanishing race), which commits nothing.
    pub fn picker_descend(&mut self) -> bool {
        let Some(next) = self.picker.roots.get(self.picker.selected).cloned() else {
            return false;
        };
        if !next.is_dir() {
            return false;
        }
        self.picker.browsing = next;
        self.picker.typed.clear();
        self.relist_picker();
        true
    }

    /// Climb to the parent of the browsed directory. `false` at the
    /// filesystem root (or with nowhere to climb from), which moves nothing.
    pub fn picker_up(&mut self) -> bool {
        let next = self
            .picker
            .browsing
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf);
        let Some(next) = next else {
            return false;
        };
        self.picker.browsing = next;
        self.picker.typed.clear();
        self.relist_picker();
        true
    }

    /// Put the selection on an absolute index, clamped to the list.
    pub fn select(&mut self, i: usize) {
        if self.mode == HomeMode::Search {
            if !self.hits.is_empty() {
                self.hit_selected = i.min(self.hits.len() - 1);
            }
        } else if !self.filtered.is_empty() {
            self.selected = i.min(self.filtered.len() - 1);
        }
    }

    /// Move the selection. Saturates rather than wrapping.
    pub fn move_by(&mut self, delta: i32) {
        if self.filtered.is_empty() {
            self.selected = 0;
            return;
        }
        let last = self.filtered.len() - 1;
        self.selected = if delta < 0 {
            self.selected.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            self.selected
                .saturating_add(delta.unsigned_abs() as usize)
                .min(last)
        };
    }

    pub fn go_first(&mut self) {
        self.selected = 0;
    }

    pub fn go_last(&mut self) {
        self.selected = self.filtered.len().saturating_sub(1);
    }

    #[must_use]
    pub fn selected_path(&self) -> Option<&Path> {
        let i = *self.filtered.get(self.selected)?;
        Some(self.entries.get(i)?.path.as_path())
    }

    /// The directory one level up, if there is one.
    ///
    /// `None` at the filesystem root, and `None` for a relative root with no
    /// parent component — `Path::new("docs").parent()` is `Some("")`, which
    /// is not a directory anyone can go to. Roots are absolute by the time
    /// they reach here (`open_home` joins a relative argument onto the
    /// working directory), so the second case is defence, not a path anyone
    /// walks.
    #[must_use]
    pub fn parent(&self) -> Option<PathBuf> {
        self.root
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
    }

    /// Point at a new root: forget everything and start over.
    ///
    /// The caller restarts the walk; this only resets state.
    pub fn set_root(&mut self, root: PathBuf, cached: Vec<Entry>) {
        self.root = root;
        self.entries = cached;
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.mtime));
        self.seen.clear();
        self.filter.clear();
        self.selected = 0;
        self.top = 0;
        self.scanning = true;
        self.unreadable = 0;
        // Back to the menu, NOT into the filter. Choosing a directory is a
        // "show me what is here" gesture; dropping the user into a filter
        // they did not ask for means the next keystroke silently hides files
        // (maintainer report, 2026-08-21).
        self.mode = HomeMode::Normal;
        self.note = None;
        self.refilter();
    }
}

/// Two rows per hit in [`HomeMode::Search`]: the name and its context line.
const HIT_ROWS: usize = 2;

/// A bound on one `read_dir`, not on the list — the picker scrolls.
const MAX_MATCHES: usize = 200;

/// One clickable segment of the current root's path.
///
/// The home screen has always shown its root as a line of text. Making the
/// segments clickable is the cheapest possible directory navigation: the
/// path is already the thing on screen that says where you are, so it may as
/// well be the thing that takes you somewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    /// What is painted for this segment — no separators.
    pub label: String,
    /// Where clicking it goes.
    pub path: PathBuf,
}

/// The root as clickable segments, shallowest first.
///
/// `$HOME` collapses into a single `~`, the way anyone reading a path expects
/// to see it — a home path is otherwise three segments of pure noise before
/// the part that means anything.
#[must_use]
pub fn crumbs(root: &Path) -> Vec<Crumb> {
    crumbs_in(root, home_dir().as_deref())
}

/// [`crumbs`] with the home directory injected, so tests never read the
/// environment — the same contract as [`directory_matches_in`].
#[must_use]
pub fn crumbs_in(root: &Path, home: Option<&Path>) -> Vec<Crumb> {
    use std::path::Component;

    let mut out: Vec<Crumb> = Vec::new();
    // Only a real prefix, and never `~` for `$HOME` itself being `/`: that
    // would swallow the whole filesystem into one segment.
    let under_home = home
        .filter(|h| h.is_absolute() && h.parent().is_some() && root.starts_with(h))
        .map(|h| (h, root.strip_prefix(h).unwrap_or(Path::new(""))));
    let (mut acc, rest) = match under_home {
        Some((h, rest)) => {
            out.push(Crumb {
                label: "~".to_string(),
                path: h.to_path_buf(),
            });
            (h.to_path_buf(), rest)
        }
        None => (PathBuf::new(), root),
    };
    for c in rest.components() {
        let label = match c {
            Component::RootDir => "/".to_string(),
            Component::Normal(s) => s.to_string_lossy().into_owned(),
            // `.` and `..` are not places a reader means to click, and a
            // Windows prefix cannot occur (the port was declined) — but
            // `components()` is exhaustive and dropping a segment silently
            // would make the accumulated path wrong for every segment after
            // it, so they are kept as they are spelled.
            Component::CurDir | Component::ParentDir | Component::Prefix(_) => {
                c.as_os_str().to_string_lossy().into_owned()
            }
        };
        acc.push(c.as_os_str());
        out.push(Crumb {
            label,
            path: acc.clone(),
        });
    }
    out
}

/// The directories the picker offers for what has been typed.
///
/// The query is read as a **path prefix**, the shell idiom: `~` expands, a
/// trailing `/` lists that directory whole, and anything else matches the
/// last component case-insensitively against its parent's subdirectories. A
/// bare word is resolved against `cwd`, so `wo` finds `./work`.
///
/// # Two rules, both learned the hard way
///
/// **The home directory itself is never offered** while nothing is typed.
/// Scanning all of `~` means descending into every cache, container,
/// virtualenv and mail spool on the machine — the one scan whose cost the
/// 6 ms measurement does not cover. Its *subdirectories* are offered, and
/// someone who genuinely means `~` can type it; it should not be one
/// keystroke away by accident.
///
/// **Nothing is hard-coded.** This replaced a fixed probe for
/// `~/Documents/GitHub` and `~/Documents`, which found nothing at all on a
/// machine that keeps its repositories somewhere else — and every machine
/// keeps them somewhere else. Listing beats guessing.
#[must_use]
pub fn directory_matches(query: &str, cwd: &Path) -> Vec<PathBuf> {
    directory_matches_in(query, cwd, home_dir().as_deref())
}

/// [`directory_matches`] against an explicit home directory.
///
/// The `_in` convention of `config.rs` and `state.rs`, and here for the same
/// reason those have it: the three tests that cover `~` used to read the
/// developer's REAL `$HOME` and `read_dir` it, guarded by
/// `let Some(home) = home_dir() else { return }`. In a container with no HOME
/// — CI, a sandbox — that guard made all three pass while asserting nothing
/// at all, which is worse than not having them. A tempdir stands in now and
/// the guards are assertions.
#[must_use]
pub fn directory_matches_in(query: &str, cwd: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let q = query.trim();
    if q.is_empty() {
        return default_roots(cwd, home);
    }
    let (dir, prefix) = split_query(q, cwd, home);
    list_dirs(&dir, &prefix)
}

/// Whether the picker's filter is a path to complete rather than text to
/// match: anything with a separator in it, or a `~` root. A bare word
/// filters the neighbourhood fuzzily; the moment a slash appears the shell
/// idiom takes over and completion runs against the filesystem.
#[must_use]
pub fn picker_path_mode(filter: &str) -> bool {
    filter.contains('/') || filter.starts_with('~')
}

/// The rows the library browser offers for a browsing directory and filter.
///
/// With no filter this is the neighbourhood in browsing order: the parent
/// (`..`, the mouse's way up), the directory itself (the orientation anchor,
/// marked "here" on screen), its children, the remembered places, then the
/// top level of `$HOME` for discovery. A typed filter fuzzy-ranks all of
/// that — best match first, ties keeping browsing order, exactly as the file
/// filter does — and a path-shaped filter falls back to [`directory_matches`]
/// instead, so an absolute path typed in full still resolves.
///
/// # Two rules, both learned the hard way
///
/// **The home directory itself is never offered** while nothing is typed.
/// Scanning all of `~` means descending into every cache, container,
/// virtualenv and mail spool on the machine. Its *subdirectories* are
/// offered, and someone who genuinely means `~` can type it; it should not
/// be one keystroke away by accident.
///
/// **Nothing is hard-coded.** This replaced a fixed probe for
/// `~/Documents/GitHub` and `~/Documents`, which found nothing at all on a
/// machine that keeps its repositories somewhere else — and every machine
/// keeps them somewhere else. Listing beats guessing.
#[must_use]
pub fn picker_contents_in(
    browsing: &Path,
    filter: &str,
    places: &[PathBuf],
    home: Option<&Path>,
    cwd: &Path,
) -> Vec<PathBuf> {
    if picker_path_mode(filter) {
        return directory_matches_in(filter, cwd, home);
    }
    let mut out: Vec<PathBuf> = Vec::new();
    if !browsing.as_os_str().is_empty() {
        if let Some(p) = browsing.parent().filter(|p| !p.as_os_str().is_empty()) {
            out.push(p.to_path_buf());
        }
        out.push(browsing.to_path_buf());
        out.extend(list_dirs(browsing, ""));
    }
    out.extend(places.iter().cloned());
    if filter.trim().is_empty()
        && let Some(h) = home
    {
        out.extend(list_dirs(h, ""));
    }
    // First seat wins; vanished directories drop out rather than offering
    // a row whose only answer is "not a directory".
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out.retain(|p| p.is_dir());
    let needle = filter.trim().to_lowercase();
    if !needle.is_empty() {
        let mut scored: Vec<(i32, PathBuf)> = out
            .into_iter()
            .filter_map(|p| crate::fuzzy::score(&p.to_string_lossy(), &needle).map(|s| (s, p)))
            .collect();
        scored.sort_by_key(|&(rank, _)| std::cmp::Reverse(rank));
        out = scored.into_iter().map(|(_, p)| p).collect();
    }
    out.truncate(MAX_MATCHES);
    out
}

/// With nothing typed: where you are, then the top level of your home.
fn default_roots(cwd: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = vec![cwd.to_path_buf()];
    if let Some(home) = home {
        out.extend(list_dirs(home, ""));
    }
    out.retain(|p| p.is_dir());
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// `(directory to list, name prefix to match)` for a typed query.
fn split_query(q: &str, cwd: &Path, home: Option<&Path>) -> (PathBuf, String) {
    let expanded = expand_typed_in(q, home);
    // The trailing slash has to be read off the STRING: a `PathBuf` drops it,
    // and it is the whole difference between "list this directory" and
    // "match this name in its parent".
    if q.ends_with('/') || q == "~" {
        return (absolutize(expanded, cwd), String::new());
    }
    let prefix = expanded
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parent = expanded
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    (absolutize(parent, cwd), prefix)
}

/// Expand a typed path for use as a root: `~` becomes `$HOME`.
///
/// Public because `PickerChoose` commits the typed text when nothing matched
/// it, and `~/notes` typed in full has to mean the same directory there as it
/// does in the match list.
#[must_use]
pub fn expand_typed(q: &str) -> PathBuf {
    expand_typed_in(q, home_dir().as_deref())
}

/// [`expand_typed`] against an explicit home directory; see
/// [`directory_matches_in`] for why that is injectable.
#[must_use]
pub fn expand_typed_in(q: &str, home: Option<&Path>) -> PathBuf {
    let Some(rest) = q.strip_prefix('~') else {
        return PathBuf::from(q);
    };
    if !rest.is_empty() && !rest.starts_with('/') {
        return PathBuf::from(q); // ~user — not ours to resolve
    }
    let Some(home) = home else {
        return PathBuf::from(q);
    };
    match rest.strip_prefix('/').filter(|r| !r.is_empty()) {
        Some(r) => home.join(r),
        None => home.to_path_buf(),
    }
}

fn absolutize(p: PathBuf, cwd: &Path) -> PathBuf {
    if p.as_os_str().is_empty() {
        cwd.to_path_buf()
    } else if p.is_relative() {
        cwd.join(p)
    } else {
        p
    }
}

/// Subdirectories of `dir` whose name starts with `prefix`, sorted.
///
/// Hidden directories stay hidden unless the prefix asks for them — the same
/// rule the shell uses, and the reason a bare `~` does not offer `.cache`.
fn list_dirs(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let needle = prefix.to_lowercase();
    let want_hidden = prefix.starts_with('.');
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            (want_hidden || !name.starts_with('.')) && name.to_lowercase().starts_with(&needle)
        })
        // `is_dir` follows symlinks on purpose: a symlinked project directory
        // is a directory to everyone except `file_type`.
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out.truncate(MAX_MATCHES);
    out
}

#[cfg(test)]
mod tests {

    // --- the clickable path row ---

    #[test]
    fn a_path_becomes_one_crumb_per_segment_deepest_last() {
        let c = crumbs_in(Path::new("/home/ada/Work/carrel"), None);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, vec!["/", "home", "ada", "Work", "carrel"]);
        // Every crumb's path is the prefix it names, so clicking one goes
        // exactly where the text above it says.
        assert_eq!(c[0].path, Path::new("/"));
        assert_eq!(c[2].path, Path::new("/home/ada"));
        assert_eq!(c.last().unwrap().path, Path::new("/home/ada/Work/carrel"));
    }

    #[test]
    fn home_collapses_to_a_single_tilde() {
        let home = Path::new("/home/ada");
        let c = crumbs_in(Path::new("/home/ada/Work/carrel"), Some(home));
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, vec!["~", "Work", "carrel"]);
        assert_eq!(c[0].path, home, "and it still goes home when clicked");

        // $HOME itself is one crumb, not zero.
        let c = crumbs_in(home, Some(home));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].label, "~");
    }

    #[test]
    fn a_path_outside_home_keeps_its_root() {
        let c = crumbs_in(Path::new("/etc/nginx"), Some(Path::new("/home/ada")));
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, vec!["/", "etc", "nginx"]);
    }

    #[test]
    fn a_home_of_slash_never_swallows_the_filesystem() {
        // A degenerate `$HOME=/` would otherwise make every path one `~`.
        let c = crumbs_in(Path::new("/etc"), Some(Path::new("/")));
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, vec!["/", "etc"]);
    }

    #[test]
    fn the_parent_is_none_at_the_top_and_never_the_empty_path() {
        let mut h = Home::new(PathBuf::from("/home/ada/Work"), vec![]);
        assert_eq!(h.parent(), Some(PathBuf::from("/home/ada")));
        h.root = PathBuf::from("/");
        assert_eq!(h.parent(), None, "the filesystem root has no up");
        // `Path::new("docs").parent()` is `Some("")` — not a place.
        h.root = PathBuf::from("docs");
        assert_eq!(h.parent(), None);
    }
    use super::*;
    use std::time::{Duration, SystemTime};

    fn e(name: &str, secs: u64) -> Entry {
        Entry {
            path: PathBuf::from(format!("/root/{name}")),
            mtime: SystemTime::UNIX_EPOCH + Duration::from_secs(secs),
        }
    }

    fn home() -> Home {
        Home::new(
            PathBuf::from("/root"),
            vec![e("alpha.md", 10), e("beta.md", 30), e("docs/gamma.md", 20)],
        )
    }

    // --- click-to-open geometry ---

    /// A terminal big enough for the banner, with the hint row showing.
    const BIG: (u16, u16, bool) = (100, 40, true);

    #[test]
    fn the_list_starts_under_the_banner_and_stops_above_the_chrome() {
        let (top, h) = list_geometry(100, 40, true, 0);
        assert_eq!(top, 8, "7 banner rows + the root line");
        assert_eq!(h, 40 - 2 - 8, "status + hint row below");
        // Hiding the hints gives the list one more row.
        assert_eq!(list_geometry(100, 40, false, 0).1, h + 1);
        // Too small for the banner: just the wordmark and the root line.
        assert_eq!(list_geometry(40, 10, true, 0).0, 2);
    }

    #[test]
    fn a_click_on_the_first_row_selects_the_first_file() {
        let h = home();
        let (top, _) = list_geometry(BIG.0, BIG.1, BIG.2, 0);
        assert_eq!(h.row_at(top, BIG.0, BIG.1, BIG.2), Some(0));
        assert_eq!(h.row_at(top + 1, BIG.0, BIG.1, BIG.2), Some(1));
        assert_eq!(h.row_at(top + 2, BIG.0, BIG.1, BIG.2), Some(2));
    }

    #[test]
    fn clicks_off_the_list_are_not_hits() {
        let h = home();
        let (top, height) = list_geometry(BIG.0, BIG.1, BIG.2, 0);
        assert_eq!(h.row_at(top - 1, BIG.0, BIG.1, BIG.2), None, "the banner");
        assert_eq!(
            h.row_at(top + height, BIG.0, BIG.1, BIG.2),
            None,
            "the status row"
        );
        assert_eq!(
            h.row_at(top + 3, BIG.0, BIG.1, BIG.2),
            None,
            "past the last of three files"
        );
    }

    #[test]
    fn an_empty_list_has_nothing_to_click() {
        let mut h = home();
        h.filter = "no-such-file".into();
        h.refilter();
        let (top, _) = list_geometry(BIG.0, BIG.1, BIG.2, 0);
        assert_eq!(h.row_at(top, BIG.0, BIG.1, BIG.2), None);
    }

    #[test]
    fn a_scrolled_window_maps_rows_to_the_files_actually_shown() {
        // A list taller than the viewport: paint windows on the stored scroll
        // offset, and the hit-test has to follow it rather than assuming
        // row 0 == item 0.
        let many: Vec<Entry> = (0..50).map(|i| e(&format!("f{i}.md"), i)).collect();
        let mut h = Home::new(PathBuf::from("/root"), many);
        let (cols, rows, hints) = (100u16, 14u16, true);
        let (top, height) = list_geometry(cols, rows, hints, 0);
        h.selected = h.filtered.len() - 1; // scrolled to the bottom
        h.clamp_scroll(usize::from(height));
        let first = h.selected - (usize::from(height) - 1);
        assert_eq!(h.top, first);
        assert_eq!(h.row_at(top, cols, rows, hints), Some(first));
        assert_eq!(
            h.row_at(top + height - 1, cols, rows, hints),
            Some(h.selected),
            "the last row is the selected one when scrolled to the end"
        );
    }

    /// The maintainer's report, 2026-08-21: scroll down, click a file, and
    /// the list jumped so the clicked file sat on the bottom row. Selecting
    /// something already on screen must move NOTHING.
    #[test]
    fn clicking_a_visible_file_scrolls_the_list_by_nothing() {
        let many: Vec<Entry> = (0..50).map(|i| e(&format!("f{i}.md"), i)).collect();
        let mut h = Home::new(PathBuf::from("/root"), many);
        let (cols, rows, hints) = (100u16, 14u16, true);
        let (top, height) = list_geometry(cols, rows, hints, 0);
        let hh = usize::from(height);

        // Scroll down past a screenful, the way the wheel does.
        for _ in 0..6 {
            h.move_by(3);
            h.clamp_scroll(hh);
        }
        let before = h.top;
        assert!(before > 0, "the list really did scroll");

        // Click the row under the pointer, wherever it is in the window.
        let clicked = h.row_at(top + 2, cols, rows, hints).unwrap();
        h.select(clicked);
        h.clamp_scroll(hh);
        assert_eq!(h.top, before, "the window must not move under the pointer");
        assert_eq!(h.selected, clicked, "and the click still lands");

        // The same file is still painted on the same row afterwards.
        assert_eq!(h.row_at(top + 2, cols, rows, hints), Some(clicked));
    }

    #[test]
    fn the_window_follows_the_selection_off_either_edge() {
        assert_eq!(window_first(0, 0, 50, 10), 0);
        assert_eq!(window_first(0, 9, 50, 10), 0, "still on screen");
        assert_eq!(window_first(0, 10, 50, 10), 1, "one row down, not a jump");
        assert_eq!(window_first(20, 15, 50, 10), 15, "scrolled back up to it");
        assert_eq!(window_first(45, 49, 50, 10), 40, "never past the end");
        assert_eq!(window_first(9, 0, 0, 10), 0, "an empty list");
        assert_eq!(window_first(9, 3, 50, 0), 0, "no room at all");
    }

    #[test]
    fn in_search_mode_a_hit_owns_two_rows() {
        let mut h = home();
        h.mode = HomeMode::Search;
        h.hits = vec![
            crate::grep::Hit {
                path: PathBuf::from("/root/alpha.md"),
                count: 2,
                first_line: "a".into(),
                matches: Vec::new(),
            },
            crate::grep::Hit {
                path: PathBuf::from("/root/beta.md"),
                count: 1,
                first_line: "b".into(),
                matches: Vec::new(),
            },
        ];
        let (top, _) = list_geometry(BIG.0, BIG.1, BIG.2, 0);
        assert_eq!(h.row_at(top, BIG.0, BIG.1, BIG.2), Some(0), "name row");
        assert_eq!(
            h.row_at(top + 1, BIG.0, BIG.1, BIG.2),
            Some(0),
            "its context line selects the SAME hit"
        );
        assert_eq!(h.row_at(top + 2, BIG.0, BIG.1, BIG.2), Some(1));
        assert_eq!(h.row_at(top + 4, BIG.0, BIG.1, BIG.2), None, "past the end");
    }

    #[test]
    fn select_clamps_and_respects_the_mode() {
        let mut h = home();
        h.select(2);
        assert_eq!(h.selected, 2);
        h.select(99);
        assert_eq!(h.selected, 2, "clamped to the last file");
        h.mode = HomeMode::Search;
        h.hits = vec![crate::grep::Hit {
            path: PathBuf::from("/root/alpha.md"),
            count: 1,
            first_line: String::new(),
            matches: Vec::new(),
        }];
        h.select(0);
        assert_eq!(h.hit_selected, 0);
        assert_eq!(
            h.selected, 2,
            "the file selection is untouched in search mode"
        );
    }

    #[test]
    fn a_click_in_the_picker_lands_on_the_row_under_it() {
        let mut h = home();
        h.mode = HomeMode::Picker;
        h.picker.roots = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        let (cols, rows) = (80u16, 24u16);
        let ((x, y, w, _), _, _) = h.picker_view(cols, rows);

        assert_eq!(h.picker_row_at(x + 1, y, cols, rows), None, "the title row");
        assert_eq!(
            h.picker_row_at(x + 1, y + 1, cols, rows),
            None,
            "the input row"
        );
        assert_eq!(h.picker_row_at(x + 1, y + 2, cols, rows), Some(0));
        assert_eq!(h.picker_row_at(x + 1, y + 3, cols, rows), Some(1));
        assert_eq!(h.picker_row_at(x + 1, y + 4, cols, rows), None, "past it");
        assert_eq!(
            h.picker_row_at(x - 1, y + 2, cols, rows),
            None,
            "left of the box"
        );
        assert_eq!(
            h.picker_row_at(x + w, y + 2, cols, rows),
            None,
            "right of the box"
        );
    }

    #[test]
    fn a_match_list_taller_than_the_screen_scrolls_inside_the_box() {
        let mut h = home();
        h.mode = HomeMode::Picker;
        h.picker.roots = (0..100).map(|i| PathBuf::from(format!("/d{i}"))).collect();
        let (cols, rows) = (80u16, 12u16);
        let ((_, y, _, height), _, visible) = h.picker_view(cols, rows);
        assert_eq!(height, rows, "the box stops at the screen");
        assert_eq!(visible, usize::from(rows) - 3);

        h.picker.selected = 40;
        h.clamp_picker_scroll(cols, rows);
        let ((_, _, _, _), first, _) = h.picker_view(cols, rows);
        assert_eq!(first, 40 + 1 - visible);
        assert_eq!(
            h.picker_row_at(cols / 2, y + 2, cols, rows),
            Some(first),
            "the top entry row is the first VISIBLE match"
        );

        // The box shrinks to its matches, but its TOP EDGE never moves —
        // otherwise the input row would walk under the cursor as the match
        // count changed with every letter typed.
        let (full_box, _, _) = h.picker_view(cols, 40);
        h.picker.roots.truncate(2);
        let (small_box, _, _) = h.picker_view(cols, 40);
        assert_eq!(small_box.1, full_box.1, "the top edge is anchored");
        assert_eq!(small_box.3, 2 + 3, "the height follows the matches");
        assert!(small_box.3 < full_box.3, "and it really did shrink");

        // Even with nothing matching, there is a row to say so on.
        h.picker.roots.clear();
        assert_eq!(h.picker_view(cols, 40).0.1, full_box.1);
        assert_eq!(h.picker_view(cols, 40).2, 1, "one row for the message");
    }

    #[test]
    fn entries_are_sorted_newest_first() {
        let h = home();
        let names: Vec<_> = h.entries.iter().map(|x| x.path.to_str().unwrap()).collect();
        assert_eq!(
            names,
            ["/root/beta.md", "/root/docs/gamma.md", "/root/alpha.md"]
        );
    }

    #[test]
    fn an_empty_filter_shows_everything() {
        assert_eq!(home().filtered.len(), 3);
    }

    #[test]
    fn filtering_is_a_case_insensitive_substring_on_the_path() {
        let mut h = home();
        h.filter = "GAM".into();
        h.refilter();
        assert_eq!(h.filtered.len(), 1);
        assert!(h.selected_path().unwrap().ends_with("gamma.md"));
    }

    /// The filter matches the path the row SHOWS — relative to the root —
    /// never the absolute one. Against `/home/me/notes/alpha.md`, `alp`
    /// found every file because the letters sat in parent directories, and
    /// a single letter matched the whole list.
    #[test]
    fn the_filter_ignores_the_root_it_cannot_see() {
        let mut h = Home::new(
            PathBuf::from("/alps/root"),
            vec![
                Entry {
                    path: PathBuf::from("/alps/root/alpha.md"),
                    mtime: SystemTime::UNIX_EPOCH,
                },
                Entry {
                    path: PathBuf::from("/alps/root/beta.md"),
                    mtime: SystemTime::UNIX_EPOCH,
                },
                Entry {
                    path: PathBuf::from("/alps/root/sub/gamma.md"),
                    mtime: SystemTime::UNIX_EPOCH,
                },
            ],
        );
        h.filter = "alp".into();
        h.refilter();
        assert_eq!(h.filtered.len(), 1, "only alpha.md shows `alp`");
        h.filter = "r".into();
        h.refilter();
        assert_eq!(h.filtered.len(), 0, "no displayed path has an r");
    }

    #[test]
    fn selection_is_clamped_when_the_filter_shrinks_the_list() {
        let mut h = home();
        h.move_by(2);
        assert_eq!(h.selected, 2);
        h.filter = "beta".into();
        h.refilter();
        assert_eq!(h.selected, 0, "selection must not dangle past the list");
    }

    #[test]
    fn movement_saturates_rather_than_wrapping() {
        let mut h = home();
        h.move_by(-5);
        assert_eq!(h.selected, 0);
        h.move_by(50);
        assert_eq!(h.selected, 2);
    }

    #[test]
    fn an_entry_arriving_during_a_scan_joins_in_sorted_order() {
        let mut h = home();
        h.push(e("newest.md", 99));
        assert!(h.entries[0].path.ends_with("newest.md"));
        assert_eq!(h.filtered.len(), 4);
    }

    /// Confirmed by probe 2026-08-21, then fixed: the cache paints first and
    /// the live walk refines it, so `entries` re-sorts newest-first under a
    /// selection that is a bare index. A file arriving above the highlight
    /// slid a DIFFERENT file under it — and Enter at that moment opened
    /// something the user never chose.
    #[test]
    fn the_selection_stays_on_its_file_while_the_scan_streams() {
        let mut h = Home::new(
            PathBuf::from("/root"),
            vec![e("a.md", 30), e("b.md", 20), e("c.md", 10)],
        );
        h.selected = 1;
        assert!(h.selected_path().unwrap().ends_with("b.md"));

        // Two newer files arrive and sort above the highlight.
        h.push_many(vec![e("y.md", 98), e("z.md", 99)]);
        assert!(
            h.selected_path().unwrap().ends_with("b.md"),
            "selection drifted to {:?}",
            h.selected_path()
        );
        assert_eq!(h.selected, 3, "and its index followed the sort");

        // An older file lands below it: nothing moves.
        h.push(e("old.md", 1));
        assert!(h.selected_path().unwrap().ends_with("b.md"));
        assert_eq!(h.selected, 3);
    }

    #[test]
    fn finishing_a_scan_keeps_the_selection_on_its_file() {
        // A stale cache entry ABOVE the selection is the case that bites: the
        // clamp alone lands on the right row only when the selection was at
        // the end, so the drop has to shift a real neighbour under it.
        let mut h = Home::new(
            PathBuf::from("/root"),
            vec![
                e("gone.md", 50),
                e("b.md", 40),
                e("c.md", 30),
                e("d.md", 20),
            ],
        );
        h.selected = 2;
        assert!(h.selected_path().unwrap().ends_with("c.md"));
        // The walk rediscovers everything except the stale one.
        h.push_many(vec![e("b.md", 40), e("c.md", 30), e("d.md", 20)]);
        h.finish_scan(0);
        assert_eq!(h.entries.len(), 3, "the stale entry is gone");
        assert!(
            h.selected_path().unwrap().ends_with("c.md"),
            "selection drifted to {:?}",
            h.selected_path()
        );
        assert_eq!(h.selected, 1, "its index followed the drop");
    }

    /// A safety net rather than a regression guard: it passes with or without
    /// the anchor, and exists so a future change cannot leave the selection
    /// dangling past the end of the list.
    #[test]
    fn a_selection_whose_file_vanishes_lands_somewhere_valid() {
        let mut h = Home::new(
            PathBuf::from("/root"),
            vec![e("kept.md", 30), e("gone.md", 20)],
        );
        h.selected = 1;
        h.push(e("kept.md", 30));
        h.finish_scan(0); // gone.md was never rediscovered
        assert_eq!(h.entries.len(), 1);
        assert!(
            h.selected_path().unwrap().ends_with("kept.md"),
            "a dangling selection is worse than a moved one"
        );
    }

    #[test]
    fn a_duplicate_from_the_cache_is_not_shown_twice() {
        // The cache is painted first, then the live walk rediscovers the same
        // files. Without dedup every entry would appear twice.
        let mut h = home();
        h.push(e("alpha.md", 10));
        assert_eq!(h.entries.len(), 3, "{:?}", h.entries);
    }

    #[test]
    fn finishing_a_scan_drops_cached_entries_the_walk_did_not_rediscover() {
        let mut h = Home::new(PathBuf::from("/root"), vec![e("stale.md", 1)]);
        h.push(e("real.md", 2));
        h.finish_scan(0);
        let names: Vec<_> = h.entries.iter().map(|x| x.path.to_str().unwrap()).collect();
        assert_eq!(names, ["/root/real.md"], "the stale cache entry must go");
        assert!(!h.scanning);
    }

    /// The whole point of the rescan: a file written while the home screen is
    /// up must arrive on it without a restart. The maintainer's report,
    /// 2026-08-29 — the walk ran once at startup and never again.
    #[test]
    fn a_rescan_surfaces_a_file_created_after_the_first_walk() {
        let mut h = home();
        h.push_many(vec![
            e("alpha.md", 10),
            e("beta.md", 30),
            e("docs/gamma.md", 20),
        ]);
        h.finish_scan(0);

        h.begin_rescan();
        h.push_many(vec![
            e("alpha.md", 10),
            e("beta.md", 30),
            e("docs/gamma.md", 20),
            e("brand-new.md", 99),
        ]);
        h.finish_scan(0);

        assert_eq!(h.entries.len(), 4);
        assert_eq!(
            h.entries[0].path,
            PathBuf::from("/root/brand-new.md"),
            "newest first, so a file just written is at the top",
        );
        assert_eq!(
            h.filtered.len(),
            4,
            "and it is in the list actually painted, not only in `entries`",
        );
    }

    /// `begin_rescan` clears `seen` for this: carrying the previous walk's set
    /// forward would make a deleted file immortal.
    #[test]
    fn a_rescan_drops_a_file_deleted_since_the_first_walk() {
        let mut h = home();
        h.push_many(vec![
            e("alpha.md", 10),
            e("beta.md", 30),
            e("docs/gamma.md", 20),
        ]);
        h.finish_scan(0);

        h.begin_rescan();
        h.push_many(vec![e("alpha.md", 10), e("docs/gamma.md", 20)]);
        h.finish_scan(0);

        let names: Vec<_> = h.entries.iter().map(|x| x.path.to_str().unwrap()).collect();
        assert_eq!(names, ["/root/docs/gamma.md", "/root/alpha.md"]);
        assert_eq!(h.filtered.len(), 2);
    }

    /// An edit reorders the list, because the list is newest-first.
    #[test]
    fn a_rescan_moves_a_file_whose_mtime_changed() {
        let mut h = home();
        h.push_many(vec![
            e("alpha.md", 10),
            e("beta.md", 30),
            e("docs/gamma.md", 20),
        ]);
        h.finish_scan(0);
        assert_eq!(h.entries[0].path, PathBuf::from("/root/beta.md"));

        h.begin_rescan();
        h.push_many(vec![
            e("alpha.md", 50),
            e("beta.md", 30),
            e("docs/gamma.md", 20),
        ]);
        h.finish_scan(0);

        assert_eq!(
            h.entries[0].path,
            PathBuf::from("/root/alpha.md"),
            "the file just touched leads the list",
        );
        assert_eq!(h.entries.len(), 3, "and it did not arrive twice");
    }

    /// The rescan runs on a timer forever, so a walk that finds nothing must
    /// cost nothing visible: no reorder, no reported change, and therefore no
    /// rewrite of a 110k-line index cache every few seconds.
    #[test]
    fn a_rescan_that_finds_nothing_new_reports_no_change() {
        let mut h = Home::new(PathBuf::from("/root"), Vec::new());
        let walk = || vec![e("alpha.md", 10), e("beta.md", 30), e("docs/gamma.md", 20)];
        let first = h.push_many(walk()) | h.finish_scan(0);
        assert!(first, "the first walk did move the list");

        h.selected = 2;
        h.begin_rescan();
        let again = h.push_many(walk()) | h.finish_scan(0);

        assert!(!again, "an unchanged tree is not a change");
        assert_eq!(h.selected, 2, "and the selection did not move under it");
        assert_eq!(h.entries.len(), 3);

        // Same reasoning one step earlier: a cache that already matches disk
        // is rediscovered, not rewritten.
        let mut warm = home();
        assert!(
            !(warm.push_many(walk()) | warm.finish_scan(0)),
            "the cache was already right"
        );
    }

    /// `scanning` drives `⟳ scanning…` in the status bar and `Looking…` in an
    /// empty list. A walk on a timer must not blink either of them.
    #[test]
    fn a_rescan_never_raises_the_scanning_indicator() {
        let mut h = home();
        h.push_many(vec![
            e("alpha.md", 10),
            e("beta.md", 30),
            e("docs/gamma.md", 20),
        ]);
        h.finish_scan(0);
        assert!(!h.scanning);

        h.begin_rescan();
        assert!(
            !h.scanning,
            "a rescan is quiet; only the user's own walk shows"
        );
        h.push(e("new.md", 40));
        assert!(!h.scanning);
    }

    #[test]
    fn selected_path_is_none_when_nothing_matches() {
        let mut h = home();
        h.filter = "zzzz".into();
        h.refilter();
        assert!(h.selected_path().is_none());
    }

    #[test]
    fn changing_root_forgets_the_previous_directory_entirely() {
        let mut h = home();
        h.filter = "alpha".into();
        h.refilter();
        h.push(e("alpha.md", 10));
        h.set_root(PathBuf::from("/other"), vec![e("new.md", 5)]);
        assert_eq!(h.root, PathBuf::from("/other"));
        assert_eq!(h.entries.len(), 1);
        assert!(
            h.filter.is_empty(),
            "a stale filter would hide the new root"
        );
        assert_eq!(
            h.mode,
            HomeMode::Normal,
            "choosing a directory shows what is there; it does not start a filter"
        );
        assert!(h.scanning);
        // The old root's paths must not survive into finish_scan.
        h.finish_scan(0);
        assert!(h.entries.is_empty(), "nothing was rediscovered");
    }

    #[test]
    fn a_batch_of_entries_reconciles_in_one_pass() {
        let mut h = Home::new(PathBuf::from("/root"), vec![e("cached.md", 5)]);
        let batch: Vec<Entry> = (0..1000).map(|i| e(&format!("f{i}.md"), i)).collect();
        h.push_many(batch);
        assert_eq!(h.entries.len(), 1001);
        // Sorted newest-first throughout.
        for w in h.entries.windows(2) {
            assert!(w[0].mtime >= w[1].mtime);
        }
        // A second batch with duplicates must not double anything.
        h.push_many(vec![e("f1.md", 1), e("new.md", 2000)]);
        assert_eq!(h.entries.len(), 1002);
        assert!(h.entries[0].path.ends_with("new.md"));
    }

    #[test]
    fn an_aborted_scan_keeps_the_cached_entries() {
        // A crashed walker must NOT wipe the list down to what it managed to
        // report — the cache is still the best available answer.
        let mut h = Home::new(
            PathBuf::from("/root"),
            vec![e("a.md", 1), e("b.md", 2), e("c.md", 3)],
        );
        h.push(e("a.md", 1)); // the walk got this far, then died
        h.abort_scan();
        assert_eq!(
            h.entries.len(),
            3,
            "cached entries survive: {:?}",
            h.entries
        );
        assert!(!h.scanning);
        assert!(h.note.is_some(), "the interruption is surfaced, not hidden");
    }

    // --- the directory picker's path completion ---

    /// A directory tree to complete against: `<tmp>/{work,workshop,.hidden,note.md}`.
    fn tree() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for sub in ["work", "workshop", ".hidden"] {
            std::fs::create_dir(d.path().join(sub)).unwrap();
        }
        std::fs::write(d.path().join("note.md"), "x").unwrap();
        d
    }

    #[test]
    fn a_title_replaces_the_name_only_when_asked_and_only_when_known() {
        let mut h = home();
        let e = h.entries[0].clone();
        let name = h.label_for(&e);
        assert!(name.contains(".md"), "off by default: {name}");

        h.show_titles = true;
        assert_eq!(
            h.label_for(&e),
            name,
            "no title read yet, so the name stands"
        );

        h.titles
            .insert((e.path.clone(), e.mtime), Some("A Real Title".into()));
        assert_eq!(h.label_for(&e), "A Real Title");

        // A file with no title of its own keeps its name forever.
        h.titles.insert((e.path.clone(), e.mtime), None);
        assert_eq!(h.label_for(&e), name);
    }

    #[test]
    fn only_the_rows_on_screen_are_worth_reading_titles_for() {
        let many: Vec<Entry> = (0..500).map(|i| e(&format!("f{i}.md"), i)).collect();
        let mut h = Home::new(PathBuf::from("/root"), many);
        assert!(
            h.visible_entries(100, 20, true).is_empty(),
            "titles are off, so nothing is worth reading"
        );
        h.show_titles = true;
        let want = h.visible_entries(100, 20, true);
        assert_ne!(want, [] as [carrel_state::scan::Entry; 0]);
        assert!(
            want.len() < 30,
            "a screenful, not the index: got {}",
            want.len()
        );
        // Once cached, they are not asked for again.
        for x in &want {
            h.titles.insert((x.path.clone(), x.mtime), None);
        }
        assert_eq!(
            h.visible_entries(100, 20, true),
            [] as [carrel_state::scan::Entry; 0]
        );
    }

    /// Nothing ever evicted from `titles`: a session that scrolls a large
    /// vault accumulates an entry per `(path, mtime)` ever painted, and an
    /// edited file adds another rather than replacing one. Fourteen rows do
    /// not need a memory of thousands.
    #[test]
    fn the_title_cache_does_not_grow_without_bound() {
        let mut h = home();
        for i in 0..(TITLE_CACHE_CAP * 2) {
            h.cache_titles(vec![(
                (
                    PathBuf::from(format!("/root/f{i}.md")),
                    SystemTime::UNIX_EPOCH,
                ),
                Some(format!("title {i}")),
            )]);
            assert!(
                h.titles.len() <= TITLE_CACHE_CAP,
                "grew to {} after {i}",
                h.titles.len(),
            );
        }
        // A batch larger than the cap is still stored — it is what the frame
        // about to be painted needs, and dropping it would mean no titles.
        let batch: Vec<_> = (0..TITLE_CACHE_CAP + 5)
            .map(|i| {
                (
                    (
                        PathBuf::from(format!("/root/g{i}.md")),
                        SystemTime::UNIX_EPOCH,
                    ),
                    None,
                )
            })
            .collect();
        h.cache_titles(batch);
        assert_eq!(h.titles.len(), TITLE_CACHE_CAP + 5);
    }

    // --- continue reading (2026-08-21) ---

    #[test]
    fn only_a_document_you_are_part_way_through_is_worth_continuing() {
        let p = || PathBuf::from("/x/doc.md");
        assert!(
            resume_from(p(), Some(0), Some(1000)).is_none(),
            "opened and not read"
        );
        assert!(
            resume_from(p(), Some(1000), Some(1000)).is_none(),
            "finished"
        );
        assert!(
            resume_from(p(), None, None).is_none(),
            "an old-format entry"
        );

        let r = resume_from(p(), Some(640), Some(4000)).expect("part way through");
        assert_eq!(r.percent, 64);
        // 36% of 4000 words at 200 wpm ≈ 7 minutes.
        assert_eq!(r.minutes_left, Some(7));

        // Under a minute says nothing rather than "0 min left".
        let r = resume_from(p(), Some(990), Some(100)).expect("nearly done");
        assert_eq!(r.minutes_left, None);
    }

    #[test]
    fn the_continue_band_costs_rows_only_when_it_has_something_to_say() {
        assert_eq!(resume_band(0), 0, "a first run looks exactly as it did");
        assert_eq!(resume_band(2), 4, "a label, two rows, and a blank");
        let (top_without, h_without) = list_geometry(100, 40, true, 0);
        let (top_with, h_with) = list_geometry(100, 40, true, 2);
        assert_eq!(top_with, top_without + 4);
        assert_eq!(h_with, h_without - 4, "the band takes from the list");
    }

    #[test]
    fn a_click_on_a_continue_row_resolves_to_that_row() {
        let mut h = home();
        h.resume = vec![
            resume_from(PathBuf::from("/a.md"), Some(500), Some(100)).unwrap(),
            resume_from(PathBuf::from("/b.md"), Some(500), Some(100)).unwrap(),
        ];
        assert_eq!(h.resume_shown(), 2);
        // Banner (7) + root line (1) + the band's label row = first entry.
        assert_eq!(h.resume_row_at(9, 100, 40), Some(0));
        assert_eq!(h.resume_row_at(10, 100, 40), Some(1));
        assert_eq!(h.resume_row_at(8, 100, 40), None, "the label");
        assert_eq!(h.resume_row_at(11, 100, 40), None, "past the band");
        // And the file list starts below it, with no overlap.
        let (top, _) = list_geometry(100, 40, true, h.resume_shown());
        assert!(top > 10, "the list must start below the band, got {top}");
    }

    #[test]
    fn nothing_typed_offers_the_current_directory_first() {
        let d = tree();
        let roots = directory_matches("", d.path());
        assert_eq!(roots.first(), Some(&d.path().to_path_buf()));
        assert!(roots.iter().all(|r| r.is_dir()), "{roots:?}");
    }

    /// A stand-in `$HOME`: `<tmp>/{alpha,beta,.cache}`. The three tests below
    /// used the developer's real one, behind a guard that returned early when
    /// there was none — so in a container they passed having asserted nothing.
    fn fake_home() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for sub in ["alpha", "beta", ".cache"] {
            std::fs::create_dir(d.path().join(sub)).unwrap();
        }
        d
    }

    #[test]
    fn the_home_directory_itself_is_never_offered() {
        // Scanning all of ~ descends into every cache, container and virtualenv
        // on the machine. It must not be one keystroke away by accident;
        // typing `~` is there for anyone who really means it.
        let h = fake_home();
        let cwd = tempfile::tempdir().unwrap();
        let roots = directory_matches_in("", cwd.path(), Some(h.path()));
        assert!(
            !roots.contains(&h.path().to_path_buf()),
            "offered $HOME: {roots:?}"
        );
    }

    #[test]
    fn nothing_typed_offers_the_home_directorys_subdirectories() {
        // The replacement for the hard-coded ~/Documents/GitHub probe, which
        // found nothing at all on a machine that keeps repositories elsewhere.
        let h = fake_home();
        let cwd = tempfile::tempdir().unwrap();
        let roots = directory_matches_in("", cwd.path(), Some(h.path()));
        assert_eq!(
            roots,
            vec![
                cwd.path().to_path_buf(),
                h.path().join("alpha"),
                h.path().join("beta"),
            ],
            "where you are, then the top level of your home — and not `.cache`",
        );
    }

    /// With no home to read — a container with no HOME — the picker still
    /// offers where you are, rather than nothing.
    #[test]
    fn no_home_at_all_still_offers_the_current_directory() {
        let cwd = tempfile::tempdir().unwrap();
        assert_eq!(
            directory_matches_in("", cwd.path(), None),
            vec![cwd.path().to_path_buf()],
        );
    }

    #[test]
    fn a_typed_prefix_lists_the_directories_it_matches() {
        let d = tree();
        let q = d.path().join("wor");
        let roots = directory_matches(q.to_str().unwrap(), Path::new("/"));
        assert_eq!(
            roots,
            vec![d.path().join("work"), d.path().join("workshop")],
            "both prefixes match, sorted",
        );
        // Files are not directories, and the match is case-insensitive.
        let q = d.path().join("NOTE");
        assert!(
            directory_matches(q.to_str().unwrap(), Path::new("/")).is_empty(),
            "a file is not a root",
        );
        let q = d.path().join("WORKS");
        assert_eq!(
            directory_matches(q.to_str().unwrap(), Path::new("/")),
            vec![d.path().join("workshop")],
        );
    }

    #[test]
    fn a_trailing_slash_lists_the_directory_whole() {
        let d = tree();
        let q = format!("{}/", d.path().display());
        assert_eq!(
            directory_matches(&q, Path::new("/")),
            vec![d.path().join("work"), d.path().join("workshop")],
            "the hidden one stays hidden",
        );
    }

    #[test]
    fn a_hidden_directory_appears_only_when_the_prefix_asks_for_it() {
        let d = tree();
        let q = d.path().join(".hid");
        assert_eq!(
            directory_matches(q.to_str().unwrap(), Path::new("/")),
            vec![d.path().join(".hidden")],
        );
    }

    #[test]
    fn a_bare_word_completes_against_the_current_directory() {
        let d = tree();
        assert_eq!(
            directory_matches("work", d.path()),
            vec![d.path().join("work"), d.path().join("workshop")],
        );
    }

    #[test]
    fn a_tilde_expands_to_the_home_directory() {
        let h = fake_home();
        let home = h.path();
        assert_eq!(expand_typed_in("~", Some(home)), home);
        assert_eq!(expand_typed_in("~/notes", Some(home)), home.join("notes"));
        // `~user` is the shell's job, not ours — it must stay literal rather
        // than silently resolving to the wrong person's home.
        assert_eq!(
            expand_typed_in("~root/x", Some(home)),
            PathBuf::from("~root/x")
        );
        // With no home there is nothing to expand to, so `~` stays literal.
        assert_eq!(expand_typed_in("~/notes", None), PathBuf::from("~/notes"));
        assert_eq!(
            directory_matches_in("~", Path::new("/tmp"), Some(home)),
            vec![home.join("alpha"), home.join("beta")],
        );
    }

    #[test]
    fn a_slash_marks_a_filter_as_a_path_and_a_bare_word_as_text() {
        assert!(!picker_path_mode(""));
        assert!(!picker_path_mode("live"));
        assert!(picker_path_mode("/live"));
        assert!(picker_path_mode("a/b"));
        assert!(picker_path_mode("~/notes"));
        assert!(picker_path_mode("~"));
    }

    /// The neighbourhood, in browsing order: the parent first (the mouse's
    /// way up), then where you are, then the children, the places, and the
    /// top of `$HOME` for discovery.
    #[test]
    fn an_empty_filter_offers_the_neighbourhood_in_browsing_order() {
        let d = tree();
        let browsing = d.path().join("work");
        std::fs::create_dir(browsing.join("inner")).unwrap();
        let fav = d.path().join("workshop");
        let h = fake_home();
        let roots = picker_contents_in(
            &browsing,
            "",
            std::slice::from_ref(&fav),
            Some(h.path()),
            Path::new("/"),
        );
        let parent = d.path().to_path_buf();
        assert_eq!(
            &roots[..4],
            &[parent, browsing.clone(), browsing.join("inner"), fav],
            "parent, here, children, places: {roots:?}",
        );
        assert!(
            roots.contains(&h.path().join("alpha")),
            "and home's top level for discovery: {roots:?}",
        );
        assert!(
            !roots.contains(&h.path().to_path_buf()),
            "$HOME itself, never"
        );
    }

    /// Typing narrows the neighbourhood fuzzily — best match first — rather
    /// than completing a path prefix.
    #[test]
    fn a_bare_word_filters_fuzzily_not_as_a_prefix() {
        let d = tree();
        let browsing = d.path().to_path_buf();
        let roots = picker_contents_in(&browsing, "worsh", &[], None, Path::new("/"));
        assert_eq!(roots, vec![d.path().join("workshop")]);
        // A subsequence, not a prefix: "wk" still finds it.
        let roots = picker_contents_in(&browsing, "wk", &[], None, Path::new("/"));
        assert!(roots.contains(&d.path().join("work")));
        // …and what matches nothing is an empty list.
        assert_eq!(
            picker_contents_in(&browsing, "zzz", &[], None, Path::new("/")),
            [] as [std::path::PathBuf; 0]
        );
    }

    /// Vanished directories drop out instead of offering a row whose only
    /// answer is "not a directory".
    #[test]
    fn a_place_that_is_gone_is_not_offered() {
        let d = tree();
        let gone = PathBuf::from("/no/such/place/at/all");
        let roots = picker_contents_in(d.path(), "", &[gone], None, Path::new("/"));
        assert!(!roots.is_empty(), "the neighbourhood still shows");
        assert!(
            roots.iter().all(|r| r.is_dir()),
            "nothing offered that is not a directory: {roots:?}"
        );
    }

    /// Drilling in moves the browsing directory and clears the filter; the
    /// highlight parks back at the top of the new listing.
    #[test]
    fn descending_lists_what_is_inside_and_climbing_comes_back() {
        let d = tree();
        let mut h = home();
        h.picker.browsing = d.path().to_path_buf();
        h.picker.roots = picker_contents_in(d.path(), "", &[], None, Path::new("/"));
        h.picker.selected = h
            .picker
            .roots
            .iter()
            .position(|r| r == &d.path().join("work"))
            .unwrap();
        assert!(h.picker_descend());
        assert_eq!(h.picker.browsing, d.path().join("work"));
        assert_eq!(h.picker.typed, "");
        assert_eq!(
            h.picker.roots[h.picker.selected],
            d.path().join("work"),
            "the highlight parks back on here"
        );
        assert!(h.picker.roots.contains(&d.path().join("work")));

        assert!(h.picker_up());
        assert_eq!(h.picker.browsing, d.path());
        assert!(h.picker.roots.contains(&d.path().join("workshop")));
    }

    #[test]
    fn climbing_stops_at_the_filesystem_root() {
        let mut h = home();
        h.picker.browsing = PathBuf::from("/");
        assert!(!h.picker_up(), "nowhere above the root");
        assert_eq!(h.picker.browsing, PathBuf::from("/"));
    }

    #[test]
    fn descending_onto_a_file_commits_nothing() {
        let mut h = home();
        let d = tree();
        h.picker.browsing = d.path().to_path_buf();
        h.picker.roots = vec![d.path().join("note.md")];
        assert!(!h.picker_descend());
        assert_eq!(h.picker.browsing, d.path());
    }

    /// Inside the box is the dialog's; outside it is a click that backs out.
    #[test]
    fn picker_contains_splits_the_screen_at_the_box_edge() {
        let mut h = home();
        h.mode = HomeMode::Picker;
        h.picker.roots = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        let (cols, rows) = (80u16, 24u16);
        let ((x, y, w, hh), _, _) = h.picker_view(cols, rows);
        assert!(h.picker_contains(x + 1, y + 2, cols, rows), "an entry row");
        assert!(h.picker_contains(x, y, cols, rows), "the title row");
        assert!(
            !h.picker_contains(x + w, y + 2, cols, rows),
            "past the edge"
        );
        assert!(
            !h.picker_contains(x + 1, y + hh, cols, rows),
            "below the box: {hh}"
        );
    }

    #[test]
    fn a_query_that_matches_nothing_is_an_empty_list() {
        let d = tree();
        let q = d.path().join("zzz");
        assert_eq!(
            directory_matches(q.to_str().unwrap(), Path::new("/")),
            [] as [std::path::PathBuf; 0]
        );
        assert_eq!(
            directory_matches("/no/such/place/at/all", Path::new("/")),
            [] as [std::path::PathBuf; 0]
        );
    }
}
