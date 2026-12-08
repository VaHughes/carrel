//! Reader state and the one pure transition over it.
//!
//! **NO RATATUI** — `scripts/check-discipline.sh` rule 6. [`update`] is a pure
//! state transition, so every behavioural test runs with no terminal and a GTK
//! frontend reuses this file verbatim. That is discipline #4 made real rather
//! than aspirational.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use carrel_core::{BlockIdx, DocByte, Document, LinkId, Matches, NodeKind, search};

use crate::action::{Action, Direction, Edge, SearchKey, Span, Where};
use crate::config;
use crate::home::{Home, HomeMode};
use crate::layout::Layout;
use crate::math_art::{self, MathBox};
use crate::scan::Entry;
use crate::state::Place;
use crate::view::ViewState;

/// What the event loop must do after a transition.
///
/// The `App` never draws and never exits; it only reports what is now true.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Idle,
    Redraw,
    Quit,
}

/// Does `target` resolve outside `root`? The one containment rule, shared by
/// links ([`App::escapes_library`]) and images (`images::contain`), so a
/// document cannot reach a file through `![](…)` that `[](…)` would have to
/// ask about first.
///
/// Both paths are canonicalized, so a symlink pointing out of the tree is
/// caught too. A target that cannot be canonicalized does not exist, and
/// whatever opens it next reports that itself.
#[must_use]
pub fn escapes_root(root: &Path, target: &Path) -> bool {
    let (Ok(root), Ok(target)) = (root.canonicalize(), target.canonicalize()) else {
        return false;
    };
    !target.starts_with(&root)
}

/// The root a file opened directly is read within: the folder you are
/// standing in when the file lies inside it, else the file's own folder.
///
/// Rooting at the file's own folder alone refused `![](../assets/x.png)` in
/// `carrel docs/guide.md`, the most ordinary repository layout there is,
/// even though the reader typed the command standing at the repository's
/// top. The working directory is "the folder you are standing in" from the
/// README, so this never widens past what the reader chose; a file outside
/// it (`carrel ../x/doc.md`, `carrel /tmp/a.md`) keeps its own folder.
///
/// `Path::new("doc.md").parent()` is `Some("")`, which canonicalizes to an
/// error and would silently disable containment, so an empty parent means
/// the working directory.
#[must_use]
pub fn direct_open_root(file: &Path, cwd: Option<&Path>) -> PathBuf {
    let own = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    // Both must resolve: `escapes_root` answers "inside" when either cannot,
    // which is right for a target about to fail its own open and wrong for
    // choosing how wide a root to grant.
    let inside = cwd.is_some_and(|cwd| match (cwd.canonicalize(), file.canonicalize()) {
        (Ok(cwd), Ok(file)) => file.starts_with(cwd),
        _ => false,
    });
    match cwd {
        Some(cwd) if inside => cwd.to_path_buf(),
        _ => own,
    }
}

#[derive(Debug)]
pub enum Mode {
    Normal,
    /// The search prompt is open. `saved` is the anchor to restore on cancel.
    Search {
        input: String,
        dir: Direction,
        saved: u32,
    },
}

/// The outline picker's transient state: what has been typed, and which row
/// of the FILTERED list is selected. See [`App::outline_matches`].
#[derive(Debug, Default)]
pub struct Outline {
    pub filter: String,
    pub selected: usize,
}

/// The help sheet's transient state: how far down it has scrolled, and the
/// filter narrowing it. Typing never leaves the sheet — it only narrows what
/// the sheet shows — so there is no selection to keep.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Help {
    pub scroll: u16,
    pub filter: String,
}

/// What `za` (or a click on a fold marker) decided to fold: a heading's
/// section, or a `<details>` region.
#[derive(Debug, PartialEq, Eq)]
pub enum FoldTarget {
    Section(carrel_core::NodeId),
    /// Index into `doc.details`.
    Details(u32),
}

/// A modal thing on screen: it takes the keys and the pointer while it is
/// up, and nothing else may open until it closes. See [`App::pane`].
///
/// A footnote peek is deliberately NOT one: it is a parenthesis that
/// whatever happens next closes, and it never refuses anything. (A long
/// one borrows the page's scroll keys while it is up — [`App::peek_key`] —
/// which is reading on in it, not something it refuses.)
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pane {
    Lightbox,
    /// The notes list or a note being written — one pane, two faces.
    Notes,
    Menu,
    Help,
    Settings,
    Outline,
    Marks,
    Backlinks,
    Forward,
    Info,
    /// The search prompt while it is being typed into.
    Search,
    /// The home screen's folder dialog.
    Picker,
}

/// What a footnote peek is to [`Pane::opened_by`]: something an action can
/// open, which a pane must refuse, but which never refuses anything itself.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Opens {
    Pane(Pane),
    Peek,
}

impl Pane {
    /// What `action` puts on screen, if it puts up anything modal.
    ///
    /// **Exhaustive on purpose**: a new `Action` fails to compile until
    /// someone decides whether it opens something, so a new pane cannot
    /// slip past the one-pane rule by being forgotten here. A pane's own
    /// opener is also its closer, which `update` lets through.
    #[must_use]
    #[allow(clippy::too_many_lines)] // one exhaustive match, one arm per action
    pub const fn opened_by(action: Action) -> Option<Opens> {
        use Action as A;
        let pane = match action {
            A::HelpToggle => Self::Help,
            A::SettingsToggle => Self::Settings,
            A::OutlineToggle => Self::Outline,
            A::MarkListToggle => Self::Marks,
            A::BacklinksToggle => Self::Backlinks,
            A::ForwardToggle => Self::Forward,
            A::InfoToggle => Self::Info,
            A::NotesToggle | A::NoteEdit | A::NoteAt(_) => Self::Notes,
            // `Enter` follows a link, but on an image block with no link
            // picked it opens the lightbox instead (`reader_update`). An
            // action that CAN open a pane is classed by that pane, so the
            // rule refuses it under any other one; refusing a follow there
            // costs nothing, since no pane's own map binds it.
            A::ImageOpen(_) | A::LinkFollow => Self::Lightbox,
            A::SearchOpen(_) => Self::Search,
            A::MenuOpen { .. } => Self::Menu,
            A::PickerOpen => Self::Picker,
            A::FootnotePeek { .. } => return Some(Opens::Peek),
            // Everything below acts inside whatever is up, or on the
            // document, or on chrome; none of it opens a modal thing.
            A::HighlightAdd
            | A::HighlightAt(_)
            | A::NoteMove(_)
            | A::NoteSelect(_)
            | A::NoteJump
            | A::NoteNext
            | A::NoteDelete
            | A::NotesExport
            | A::NoteInput(_)
            | A::Scroll(..)
            | A::GoToStart
            | A::GoToEnd
            | A::GoToRow(_)
            | A::BlockStep(_)
            | A::Recenter(_)
            | A::SearchKey(_)
            | A::MatchStep(_)
            | A::LinkStep(_)
            | A::ImageStep(_)
            | A::ImageAllow(..)
            | A::LinkOpen(_)
            | A::Back
            | A::Forward
            | A::BackTo(_)
            | A::Dismiss
            | A::CloseFile
            | A::ThemeCycle
            | A::TableToggle
            | A::TableScroll { .. }
            | A::HintsToggle
            | A::BreadcrumbToggle
            | A::FocusToggle
            | A::FoldToggle
            | A::FoldAll
            | A::UnfoldAll
            | A::FoldAt(_)
            | A::SelectAnchor(_)
            | A::SelectDrag(_)
            | A::DragScroll(_)
            | A::SelectRelease
            | A::SelectWord(_)
            | A::SelectBlock(_)
            | A::RenderedToggle
            | A::FootnoteJump
            | A::FootnoteJumpAt(_)
            | A::PeekGo
            | A::PeekScroll(_)
            | A::BacklinksMove(_)
            | A::BacklinksOpen
            | A::BacklinksOpenAt(_)
            | A::ForwardMove(_)
            | A::ForwardOpen
            | A::ForwardOpenAt(_)
            | A::OutlineJumpTo(_)
            | A::HomeUp
            | A::HomeCrumb(_)
            | A::GoHome
            | A::HomeResume(_)
            | A::MarkToggle
            | A::MarkNext
            | A::MarkListMove(_)
            | A::MarkListJump
            | A::MarkListJumpAt(_)
            | A::FollowToggle
            | A::AutoToggle
            | A::AutoTick
            | A::CodeStep(_)
            | A::TaskStep(_)
            | A::ChangeStep(_)
            | A::SiblingOpen
            | A::TaskOpen
            | A::YankBlock
            | A::YankBlockAt(_)
            | A::CopyRef(_)
            | A::CopySection(_)
            | A::CopyQuote
            | A::NotesCopy
            | A::OutlineMove(_)
            | A::OutlineKey(_)
            | A::HelpKey(_)
            | A::HelpRun(_)
            | A::OutlineJump
            | A::OutlineJumpAt(_)
            | A::CrumbJump(_)
            | A::ScrollTo(_)
            | A::Hover(_)
            | A::MenuMove(_)
            | A::MenuHover(_)
            | A::MenuChoose
            | A::MenuPick(_)
            | A::MenuClose
            | A::LinkCopy
            | A::Absorb
            | A::PaneClose
            | A::Quit
            | A::HomeMove(_)
            | A::HomePage(_)
            | A::HomeSelect(_)
            | A::HomeGo(_)
            | A::MeasureStep(_)
            | A::WelcomeOpen
            | A::SettingsMove(_)
            | A::SettingsAdjust(_)
            | A::SettingsPickAt(_)
            | A::HomeOpen
            | A::HomeKey(_)
            | A::HomeNormalMode
            | A::HomeFilterMode
            | A::HomeSearchMode
            | A::HomeOpenResults
            | A::HomeTags
            | A::TagOpen(_)
            | A::HomeOpenTags
            | A::HomeSort
            | A::PickerSelect(_)
            | A::PickerChoose
            | A::PickerCancel
            | A::PickerDescend
            | A::PickerUp => return None,
        };
        Some(Opens::Pane(pane))
    }

    /// Does `action` do nothing but open a pane? Such an opener replaces
    /// whatever pane is up (see `refuses` in `update`); one that also acts
    /// on the page is refused under a pane instead.
    ///
    /// Also the list of keys `key_action` lets through a pane with no text
    /// field to the page's own map — one list, so the key that may replace
    /// a pane and the action `update` lets replace it cannot disagree.
    #[must_use]
    pub const fn switches(action: Action) -> bool {
        matches!(
            action,
            Action::HelpToggle
                | Action::SettingsToggle
                | Action::OutlineToggle
                | Action::MarkListToggle
                | Action::BacklinksToggle
                | Action::ForwardToggle
                | Action::InfoToggle
                | Action::NotesToggle
                | Action::SearchOpen(_)
                | Action::PickerOpen
                | Action::MenuOpen { .. }
        )
    }
}

/// Which screen is in front of the reader.
///
/// The reader's own state (`doc`, `layout`, `view`) always exists; on the home
/// screen it simply holds an empty document, so no reader invariant ever sees a
/// half-initialised value.
#[derive(Debug)]
pub enum Screen {
    /// Boxed: `Home` carries the entry list, so an unboxed variant would make
    /// every `App` pay for it even while reading.
    Home(Box<Home>),
    Reader,
}

/// Both laid-out forms of one math block.
///
/// Pure functions of the expression and therefore **width-independent**: a
/// resize selects between them, it never recomputes them.
#[derive(Clone, Debug)]
pub struct MathArt {
    pub display: MathBox,
    pub inline: MathBox,
}

/// Which rendering a math block gets at a given width. See [`App::math_form`].
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum MathForm {
    /// Full 2D box art.
    Display,
    /// The single-row form, when the art is wider than the viewport.
    Inline,
    /// The literal LaTeX source: unparseable, too wide even inline, or the
    /// user pressed the rendered-blocks toggle.
    Source,
}

/// The history entry that stands for a [`Desk`]: a generated document has no
/// path to go back to, so the trail names it `\0desk/<index>` and the
/// navigation reopens it from memory — the `(stdin)` sentinel's idea, for a
/// document carrel wrote. The NUL is what makes it a name no file can have.
const DESK: &str = "\0desk";

fn desk_entry(i: usize) -> PathBuf {
    PathBuf::from(format!("{DESK}/{i}"))
}

fn desk_index(p: &Path) -> Option<usize> {
    p.to_str()?
        .strip_prefix(DESK)?
        .strip_prefix('/')?
        .parse()
        .ok()
}

/// A document that was just written in the folder being read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sibling {
    /// The most recently written one.
    pub path: PathBuf,
    /// How many others were written too.
    pub more: u32,
}

/// A generated document the reader can come back to: search results, tags,
/// or the tutorial. Source, annotations, bookmarks, and collapsed sections
/// stay in memory for Back/Forward. The source is unchanged, so its byte
/// positions and node IDs remain valid when parsed again.
///
/// (Search results used to be "a desk, not a place": following a hit pushed
/// no history, so the only way back to the results was to search again. The
/// tags page showed what that costs, and what it takes to fix.)
#[derive(Clone, Debug, Default)]
pub struct Desk {
    pub root: PathBuf,
    pub label: String,
    pub src: String,
    pub folded: std::collections::HashSet<carrel_core::NodeId>,
    pub folded_details: std::collections::BTreeSet<u32>,
    pub marks: Vec<u32>,
    pub notes: Vec<crate::marginalia::Annotation>,
}

/// Session-only search history. Nothing typed here is written to disk.
#[derive(Debug, Default)]
pub struct RecentSearches {
    entries: Vec<String>,
    browsing: Option<(usize, String)>,
}

impl RecentSearches {
    fn record(&mut self, input: &str) {
        self.browsing = None;
        if input.trim().is_empty() || input.len() > 4096 {
            return;
        }
        self.entries.retain(|entry| entry != input);
        self.entries.push(input.to_owned());
        if self.entries.len() > 20 {
            self.entries.remove(0);
        }
    }

    fn recall(&mut self, input: &mut String, direction: Direction) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        match (&mut self.browsing, direction) {
            (None, Direction::Backward) => {
                self.browsing = Some((self.entries.len() - 1, input.clone()));
            }
            (Some((index, _)), Direction::Backward) if *index > 0 => *index -= 1,
            (Some((index, _)), Direction::Forward) if *index + 1 < self.entries.len() => {
                *index += 1;
            }
            (Some(_), Direction::Forward) => {
                *input = self.browsing.take().expect("browsing history").1;
                return true;
            }
            _ => return false,
        }
        input.clone_from(&self.entries[self.browsing.as_ref().expect("browsing history").0]);
        true
    }
}

// Four independent on/off facts (rendered blocks, card view, hints,
// streaming) are four bools; an enum would invent states that cannot occur.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct App {
    pub screen: Screen,
    pub doc: Document,
    pub matches: Option<Matches>,
    /// Moved between reader and home entry loops; never persisted.
    pub search_history: RecentSearches,
    pub layout: Layout,
    pub view: ViewState,
    pub mode: Mode,
    pub path: String,
    /// The open file on disk, for resolving relative links. `None` until a
    /// real file is opened — and `None` for a piped document, which is what
    /// keeps the reloader and position persistence inert in pager mode.
    pub file: Option<PathBuf>,
    /// The background stdin producer is still open, even on another page.
    /// Use `is_live_pipe()` for behavior of the document currently shown.
    pub streaming: bool,
    /// The limit the pipe was cut at, if it was ([`crate::stream::Stop`]).
    /// Kept on the pipe rather than written once into `path`: the label is
    /// rebuilt whenever the pipe comes back into view, and rebuilding it
    /// from `streaming` alone said plain `(stdin)` after a link round trip.
    pub pipe_stop: Option<crate::stream::Stop>,
    /// The cut has not been told yet — it happened while another document
    /// was on screen, so the note waits for the pipe to be shown again.
    pub pipe_stop_unseen: bool,
    /// The backlinks pane, while it is open. `None` means closed; the rows
    /// stream in from `links.rs` and the event loop appends them.
    pub backlinks: Option<Backlinks>,
    /// The forward-links pane, while it is open. Derived whole at open —
    /// see [`Forward`].
    pub forward: Option<Forward>,
    /// The bookmark list (`"`) while it is up. Only the cursor lives here —
    /// the rows derive from `marks` at every use, so a mark added or cleared
    /// under the pane shows immediately.
    pub mark_list: Option<usize>,
    pub notes: crate::annotation_state::Notes,
    /// The settings pane's highlighted row, and whether it is open at all.
    pub settings: Option<usize>,
    /// Whether a wide file list shows the selected document beside it. The
    /// copy paint reads is `Home::show_preview`; this is the one the settings
    /// pane writes — the `titles` arrangement exactly.
    pub preview: bool,
    /// Whether the file list labels rows from frontmatter. The live copy
    /// that paint reads is `Home::show_titles`; this is the one the
    /// settings pane writes, and the two are kept in step by `update`.
    pub titles: bool,
    /// The palette's name, for the settings pane to show. `theme.rs` owns
    /// colours and so imports ratatui, which `app.rs` may never do (rule 6)
    /// — `main.rs` sets this at startup (`apply_config`) and after every
    /// round of input (`drain_outboxes`), the same contract as
    /// [`App::image_kind`].
    pub theme_name: &'static str,
    /// The section tree in the left margin is wanted (config `outline_margin`).
    /// Whether it actually shows also needs [`Self::gutter_w`].
    pub outline_margin: bool,
    /// Long words may be divided to fill narrow rows (config `hyphenate`).
    /// A preference, not a promise: whether THIS document's words are
    /// divided is [`carrel_core::hyphenation_for`]'s call, asked at every
    /// relayout rather than cached, so it cannot go stale across a reload,
    /// a followed link or a growing pipe.
    pub hyphenate: bool,
    /// Bookmarks for the open document, in document order.
    ///
    /// **Doc bytes**, so they survive reflow and resize by construction —
    /// the same currency as a search match and the scroll anchor. They do
    /// NOT survive an edit to the file, which is honest for a reader and is
    /// said so in the help.
    pub marks: Vec<u32>,
    /// The bookmarks as the state file last had them, read or written by
    /// this session: what `save_marks` merges against.
    marks_loaded: Vec<crate::state::Place>,
    /// What the last reload could not find, kept for the next (see
    /// `reload_from`). Private: nothing outside a reload reads it.
    reload_hold: Option<ReloadHold>,
    /// May this document be sniffed as a raw diff? Set per document by
    /// whoever opened it — see `Self::parse_adapting`.
    pub diff_ok: bool,
    /// `--diff` / `--no-diff`: a command-line override that outranks the
    /// per-document rule for the whole run.
    pub diff_forced: Option<bool>,
    /// Pinned to the end of a growing document.
    ///
    /// **Deliberately starts OFF, even for a pipe.** Nothing may move under
    /// the reader unless they asked for it; `F` asks, and so does `G` while
    /// streaming, because going to the end of a document that is still being
    /// written is a statement about wanting the end.
    pub following: bool,
    /// The code block the block cursor sits on, if any. Paint marks it and
    /// `y` copies it.
    pub code_focus: Option<BlockIdx>,
    /// The breadcrumb band is wanted (config/`B`). Whether it actually shows
    /// also needs [`Self::band`] — a document with no headings reserves no
    /// rows for a band that would be permanently blank.
    pub breadcrumb: bool,
    /// Cached at parse like `words`: does the document have any heading at
    /// all? Height must be stable while reading, so this is a per-document
    /// fact, not a per-frame scan.
    has_headings: bool,
    /// The accumulated piped document, retained so `Ctrl-O` can come back to
    /// it after following a link out — a pipe has no path to re-read.
    pub piped: Option<String>,
    pub piped_notes: Vec<crate::marginalia::Annotation>,
    piped_marks: Vec<crate::state::Place>,
    piped_folds: Vec<String>,
    /// Folded heading ids. Doc-space and width-independent, so fold state
    /// cannot be invalidated by reflow, by construction. Reload carries the
    /// named folds to new IDs rather than reusing IDs from the old parse.
    pub folded: std::collections::HashSet<carrel_core::NodeId>,
    /// Folded `<details>` regions, by index into `doc.details`. The same
    /// currency as `folded`; reload restores them by their summary keys.
    pub folded_details: std::collections::BTreeSet<u32>,
    /// Where we came from: `(document, kept place)` pairs. `Ctrl-O` pops.
    /// A place follows its paragraph through edits, including while away.
    ///
    /// Capped, like every other remembered list here — auto-repeat on `%` or
    /// Tab+Enter reaches thousands of entries in seconds, and this was the
    /// only structure in the state layer that grew without a bound or a
    /// sentence saying why it need not.
    pub history: Vec<(PathBuf, Place)>,
    /// The link `Tab` has selected, if any.
    pub selected_link: Option<LinkId>,
    /// Pixel dimensions of decoded images, by block. Plain numbers — the
    /// protocol state lives with the painter, never here.
    pub image_dims: HashMap<BlockIdx, (u32, u32)>,
    /// Wikilink targets resolved to files, rebuilt at every `open_path`.
    /// Only resolved links appear; a missing key means "no note by that
    /// name" as of open time. Plain data — render reads it for `file://`
    /// OSC 8 wrappers.
    pub wiki: HashMap<LinkId, PathBuf>,
    /// Rendered mermaid box art by block, streamed in like image dims. Art
    /// is presentation-shaped but width-INDEPENDENT (fixed-width text), so
    /// it may live in state; a block with no entry paints as source.
    pub diagram_art: HashMap<BlockIdx, Vec<String>>,
    /// Mermaid blocks a limit kept as source, and which limit: the block
    /// says so on its gap row, and `r` counts them. A block that is merely
    /// not drawable (a syntax error, an unknown family) is not here.
    pub diagram_refused: HashMap<BlockIdx, crate::diagrams::Refused>,
    /// Laid-out math art by block, both forms, computed ONCE per document.
    /// A `MathExpr` has no width input, so a resize chooses between the forms
    /// (see [`App::math_form`]) and never recomputes them. A block absent from
    /// this map failed to parse and renders as its literal LaTeX source.
    pub math_art: HashMap<BlockIdx, MathArt>,
    /// `m` flips every RENDERED block -- mermaid diagrams and math alike --
    /// between art and source, like `t` for
    /// tables.
    pub show_rendered: bool,
    /// The terminal's cell size in pixels, set once at startup by the
    /// frontend. `(8, 16)` is the conservative guess when detection fails.
    pub font_px: (u16, u16),
    /// A one-shot status-bar note; cleared by the next action.
    pub note: Option<String>,
    /// Where the picker persists its choice. `None` — the constructor
    /// default — persists nothing, so unit tests can drive `update` freely.
    /// The BINARY sets this at startup; forgetting that shows up in the pty
    /// smoke, not as a stomped developer config. (A home.rs test once wrote
    /// `root = /tmp/.tmpXXXXXX` into the real config on every test run.)
    /// The root for a session with no file list: a file opened directly
    /// ([`direct_open_root`]) or a pipe (the working directory). Injected by
    /// the binary like [`Self::config_dir`], and fixed for the session: a
    /// link followed out of it does not move it.
    ///
    /// Read it through [`Self::library_root`], never directly: when there
    /// is a file list, ITS root is the library, and that one moves.
    ///
    /// `None` disables containment, which is what the state layer's own
    /// tests want; the binary always sets it.
    pub library_root: Option<std::path::PathBuf>,
    /// A link that leaves the library, waiting for a second Enter. One-shot:
    /// cleared by stepping to another link or by changing document.
    pending_open: Option<(LinkId, std::path::PathBuf)>,
    pub config_dir: Option<std::path::PathBuf>,
    /// The directory `carrel` was run from, as it was at startup. Same
    /// contract as [`Self::config_dir`]: `None` in every constructor, set by
    /// the BINARY, so no test's picker ever reads the developer's real
    /// working directory.
    ///
    /// This is where `d` opens (maintainer report, 2026-09-01), and it is
    /// deliberately NOT the home screen's root: with a saved `root =` in the
    /// config the two differ from the first frame, and the one the reader
    /// means by "here" is the one they typed the command in.
    pub launch_dir: Option<std::path::PathBuf>,
    /// The root a results document's links resolve against. A results
    /// document is pathless like a pipe, but its links are library paths —
    /// they resolve against the searched root, not the working directory a
    /// pipe uses. Set by opening results, cleared by opening anything else.
    pub results_root: Option<std::path::PathBuf>,
    /// The tags page's request: asked for, ready, or neither. On `App`
    /// rather than on the file list, because the reader asks too.
    pub tags: crate::tags::Request,
    /// The tag to open the page at, when a tag was what was clicked.
    pub tags_focus: Option<String>,
    /// The blocks the last reload changed or added, in order. Marked in the
    /// margin; `c` steps through them. Emptied by the next document, the
    /// next reload, and `Esc`.
    pub changed: Vec<BlockIdx>,
    /// What the document's blocks were when the reader last acknowledged
    /// them; reloads are compared against this. See [`Self::reload`].
    change_base: Option<HashMap<u64, u32>>,
    /// The entry the last `c` or `X` landed on, and the row the view was
    /// left at. See [`Self::step_index`].
    step_cursor: Option<(StepKind, usize, u32)>,
    /// A document written beside this one since it was opened, for the
    /// status row to offer. Set by the event loop's watcher, never by
    /// `update`, which does no I/O.
    pub sibling: Option<Sibling>,
    /// An open footnote peek. Not a pane: see [`crate::peek`].
    pub peek: Option<crate::peek::Peek>,
    /// Every `[^name]` reference as `(start, len)` doc bytes, in order.
    /// Found when the document arrives, because the painter registers each
    /// one on screen as a button every frame and finding them is a scan of
    /// the whole text.
    pub footnote_marks: Vec<(u32, u32)>,
    /// Every tag written on a metadata card: its doc bytes and its name, in
    /// order. Found when the document arrives, for the footnote marks'
    /// reason and a worse one: finding them reads the whole card, and the
    /// painter asked again for each of the card's rows on every frame, so a
    /// long `tags:` list took seconds a frame to scroll.
    pub card_tags: Vec<(std::ops::Range<u32>, String)>,
    /// Links that lead nowhere; see `Self::find_dead_links`. Painted
    /// struck through.
    pub dead_links: std::collections::HashSet<LinkId>,
    /// The file each relative link names, for the ones that name one: found
    /// by the same single look at the disk that finds the dead ones
    /// (`Self::find_dead_links`), under the same folder rule. What the
    /// hyperlink pass hands a terminal for a local link is this file's
    /// address; a link with no entry here and no scheme gets no hyperlink.
    pub link_files: HashMap<LinkId, PathBuf>,
    /// `(done, total)` task items; see [`Self::task_counts`].
    task_counts: (u32, u32),
    /// Every generated document opened since the file list, in the order
    /// they were opened; history entries name them by index. Emptied when
    /// the reader returns to the file list. See [`Desk`].
    pub desks: Vec<Desk>,
    /// Which desk is the open document, if one is.
    pub on_desk: Option<usize>,
    /// Where `Back` came from, newest last: what `Forward` returns to. Any
    /// new departure empties it — the branch you did not take is gone, as in
    /// every browser.
    pub future: Vec<(PathBuf, Place)>,
    /// Where reading positions persist. Same contract as `config_dir`:
    /// `None` in every constructor, set by the BINARY at startup, so no test
    /// can ever write the real state file.
    pub state_dir: Option<std::path::PathBuf>,
    /// When `false` (the default), an overflowing table lays out as cards
    /// instead of horizontally scrolling columns. `t` flips this. See
    /// [`Action::TableToggle`].
    pub wrap_tables: bool,
    /// Transient horizontal viewport per table; discarded when text changes.
    pub table_offsets: HashMap<BlockIdx, u32>,
    /// The lamplight hint footer is showing. `H` and a click on the lamp
    /// toggle it; persisted through `config_dir` so the choice sticks.
    pub hints: bool,
    /// `Some` while the help overlay is up: the sheet's row offset (clamped
    /// by the painter against its content) and the filter narrowing it.
    pub help: Option<Help>,
    /// Full-screen image viewer; opening it never changes the reading anchor.
    pub lightbox: Option<BlockIdx>,
    pub image_errors: HashMap<BlockIdx, String>,
    /// The image blocks the folder rule refused in this parse, each with the
    /// CANONICAL path it leads to: what [`Action::ImageAllow`] consents to.
    /// Written by `images::plan`, forgotten with the parse.
    pub image_outside: HashMap<BlockIdx, std::path::PathBuf>,
    /// Images outside the folder the reader chose to see, by canonical path.
    ///
    /// In memory only, never written anywhere, so a restart asks again. It
    /// outlives a reload (the reader chose the FILE, and a reload is the
    /// same file) and a switch to another document naming the same image:
    /// consent is "carrel may open this file for me", which does not depend
    /// on who names it, and nothing a second document can do with it leaves
    /// the screen — carrel sends nothing anywhere. Asking again on `Ctrl-O`
    /// back would teach clicking through the question. A different path,
    /// a symlink swapped to point elsewhere included, is a different
    /// canonical path and is refused as before. Only grows, so its length
    /// is the generation `images::sync_key` replans on.
    pub image_consent: std::collections::HashSet<std::path::PathBuf>,
    /// Bumped every time `image_outside` is planned afresh. The lightbox's
    /// `[show]` and Enter carry the value they were offered under, and
    /// [`Action::ImageAllow`] with any other consents to nothing: a block
    /// index from a frame painted for another parse names another file.
    pub image_plan: u32,
    /// `Some` while the outline picker is up. The heading list itself is
    /// DERIVED from `doc` at every use — nothing here can go stale.
    pub outline: Option<Outline>,
    /// The open menu, if one is. Above every pane in modal precedence, and
    /// therefore checked before them: a menu is the last thing opened and
    /// the first thing that must answer for a key.
    pub menu: Option<crate::menu::Menu>,
    /// The cell the pointer is on, for the hover decoration.
    ///
    /// A CELL, not a target: the painter re-asks its own registry every
    /// frame, so a scroll under a still pointer moves the highlight to
    /// whatever is there now, and a target that stopped being painted stops
    /// being lit with no bookkeeping. **Never load-bearing** — see
    /// [`Action::Hover`].
    pub hover: Option<(u16, u16)>,
    /// This reader has never remembered a reading position.
    ///
    /// `false` in the constructor and set by the binary, the same contract
    /// as `config_dir` and `state_dir`: nothing in the library may decide
    /// what the real state directory holds. Drives the one-time footer
    /// invitation, and is cleared by the first thing the reader does.
    pub first_run: bool,
    /// Set by [`Action::GoHome`] when there is no home screen to go back to.
    ///
    /// An outbox, like `clipboard` and `theme_cycle`: building a home screen
    /// means starting a filesystem walk, and the state layer does no I/O.
    /// The reader's loop breaks on this and hands the root to `open_home`.
    pub goto_home: Option<std::path::PathBuf>,
    /// Set by [`Action::ThemeCycle`], drained by the event loop.
    ///
    /// The active palette is presentation state and never enters this
    /// (ratatui-free) type — but the ACTION has to be routable like every
    /// other, or a menu row that cycles themes would need the loop to
    /// intercept it before `update` ever saw it, which is exactly the
    /// second-copy-of-a-precedence-chain that `key_action` exists to stop.
    /// So it leaves through the outbox `clipboard` already established.
    pub theme_cycle: bool,
    /// The document-info card is showing (`I`). Pure presentation intent —
    /// the rows are derived fresh at every paint.
    pub info: bool,
    /// Scroll within the information card, never within the document.
    pub info_scroll: usize,
    /// The info card's count of distinct local destinations, taken when the
    /// card opens and again when the document reloads under it. Counting
    /// resolves every link against the disk, which a paint must never do —
    /// and the card is painted every frame it is up.
    pub info_links: Option<LinkCounts>,
    /// Spotlight (`S`): dim every block but the one nearest the centre of
    /// the view. Presentation only — the painter reads it, nothing else.
    pub focus: bool,
    /// Auto-read (`A`): the event loop sends [`Action::AutoTick`] on its own
    /// cadence and each one drifts a row. Any deliberate motion turns this
    /// off — nothing keeps moving once the reader takes the wheel.
    pub auto_read: bool,
    /// When the open file last changed on disk. Captured once at open by
    /// whoever did the reading (the binary or [`Self::open_path`]); `None`
    /// for a piped document. State-layer I/O stops there.
    pub mtime: Option<std::time::SystemTime>,
    /// The mouse selection, in doc bytes — the same currency as a search
    /// match, so reflow and resize cannot invalidate it.
    pub selection: Option<std::ops::Range<u32>>,
    /// The cluster the current drag started on. `None` when no drag is live.
    pub sel_anchor: Option<(u32, u32)>,
    /// The byte a completed click on a heading just folded or unfolded at,
    /// held for exactly one action: if that action is the second press of
    /// a double-click, the fold is put back and the word under the FIRST
    /// press is selected. A double-click on a heading word used to collapse
    /// the section as well, because its first half is a completed click.
    pub click_fold: Option<u32>,
    /// The last setting changed could not be written to the config.
    pub setting_unsaved: bool,
    /// One-shot clipboard outbox: the state machine fills it, the event loop
    /// drains it into an OSC 52 escape. The state layer never does I/O.
    /// A [`Clip`], not a `String`, so no copy path can skip the cleaning.
    pub clipboard: Option<Clip>,
    /// The home screen this document was opened from, if any. `q` restores
    /// it — entries, filter, and scroll intact — instead of quitting.
    pub home_stash: Option<Box<Home>>,
    pub cols: u16,
    pub rows: u16,
    /// Words in the document, counted once when it is parsed — a per-frame
    /// count would be O(n) on every keystroke. Feeds [`Self::minutes_left`].
    pub words: usize,
    /// The reading measure in columns; `0` is off (full bleed). Constructors
    /// carry [`config::DEFAULT_MEASURE`] and `main.rs` alone reads the config
    /// file — the same contract as `config_dir` and `state_dir`, and for the
    /// same reason: a test must never be able to reach the real config.
    pub max_width: u16,
    /// How this terminal is actually drawing images, for the info card to
    /// report. `None` in every constructor — `main.rs` sets it at startup,
    /// the same contract as [`App::config_dir`]. It exists because carrel
    /// falls back to coloured half-blocks on nearly every terminal (the
    /// kitty and sixel probes are deliberately never run: the stdio query
    /// hangs) and said nothing about it, while the README promised the
    /// kitty protocol.
    pub image_kind: Option<&'static str>,
}

/// Reader page margins, in cells: the text is inset from the terminal edges
/// so the page reads like a page (field note). These live inside
/// [`App::text_size`] — the ONE function paint geometry and layout width are
/// both derived from — so wrapping and painting cannot disagree about them.
/// The scrollbar keeps the true right edge and the status bar the full width;
/// margins belong to the text alone.
/// Width of the margin outline when it shows.
pub const GUTTER_W: u16 = 22;

pub const PAD_LEFT: u16 = 2;
pub const PAD_RIGHT: u16 = 2;
pub const PAD_TOP: u16 = 1;
pub const PAD_BOTTOM: u16 = 1;

/// Words per minute assumed for the reading estimate.
///
/// 200 is the conservative end of the usual adult prose range (200–250) and is
/// deliberately not tunable: the number is an *estimate offered to a reader*,
/// not a measurement, and a config key would imply a precision it does not
/// have. Code blocks and tables read slower than prose, so a code-heavy
/// document will over-estimate; that is accepted.
pub const READING_WPM: usize = 200;

/// How often auto-read (`A`) asks for the next row. The event loop owns the
/// clock; this only documents the pace. 300 ms is two hundred rows a minute
/// — brisk enough to feel like reading, gentle enough to stop mid-sentence.
pub const AUTO_READ_MS: u64 = 300;

/// How often a selection drag held above or below the text scrolls it. The
/// event loop owns the clock, as for [`AUTO_READ_MS`]. 50 ms is twenty rows
/// a second on the status row — near what a GUI text view does — and each
/// row further out adds a row per tick, up to [`DRAG_SCROLL_MAX`].
pub const DRAG_SCROLL_MS: u64 = 50;

/// The most rows one drag-autoscroll tick moves.
pub const DRAG_SCROLL_MAX: u32 = 3;

/// Why a document cannot be left while a note on it is being written.
const LEAVE_WITH_DRAFT: &str = "a note is being written — save it (Enter) or cancel it (Esc) first";

/// Epoch seconds as `YYYY-MM-DD HH:MM UTC`, no calendar library — Howard
/// Hinnant's `civil_from_days` arithmetic, which every state timestamp here
/// already implicitly assumes.
///
/// UTC, and it says so. Carrel links no time-zone data and local time
/// through libc needs `unsafe`, which this workspace forbids; unlabeled,
/// the card showed 20:37 for a file `ls -l` dated 15:37, and near midnight
/// the wrong day.
#[must_use]
pub fn format_epoch(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// Whitespace-separated runs in the display text.
///
/// Space 2 is already flattened and decorations are paint-time, so this counts
/// what is actually on screen — no markup, no table separators, no quote bars.
fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// The prose budget inside a given bleed budget. `max_width == 0` means the
/// measure is off, which must reproduce the pre-measure geometry exactly.
const fn measure_of(bleed: u16, max_width: u16) -> u16 {
    if max_width == 0 || bleed < max_width {
        bleed
    } else {
        max_width
    }
}

impl App {
    /// A pane that cannot expose its choices may only be closed or resized.
    /// Painting and input use this same predicate, including wrapped settings.
    #[must_use]
    pub fn blocked_pane(&self) -> Option<(&'static str, Action)> {
        let card = self.pane_card()?;
        (!self.pane_fits(self.pane_rows())).then_some(card)
    }

    /// The open pane's name and closer, for the "needs room" card.
    fn pane_card(&self) -> Option<(&'static str, Action)> {
        Some(if self.lightbox.is_some() {
            ("image", Action::Dismiss)
        } else if self.notes.draft.is_some() || self.notes.pane.is_some() {
            ("notes", Action::Dismiss)
        } else if self.menu.is_some() {
            ("menu", Action::MenuClose)
        } else if self.help.is_some() {
            ("help", Action::Dismiss)
        } else if self.settings.is_some() {
            ("settings", Action::SettingsToggle)
        } else if self.outline.is_some() {
            ("outline", Action::OutlineToggle)
        } else if self.mark_list.is_some() {
            ("bookmarks", Action::MarkListToggle)
        } else if self.backlinks.is_some() {
            ("links here", Action::BacklinksToggle)
        } else if self.forward.is_some() {
            ("links", Action::ForwardToggle)
        } else if self.info {
            ("document", Action::InfoToggle)
        } else if self
            .home()
            .is_some_and(|h| h.mode == crate::home::HomeMode::Picker)
        {
            ("folder", Action::PickerCancel)
        } else {
            return None;
        })
    }

    /// Can the open pane show its choices in `room` rows? The lightbox, the
    /// notes pane and a menu are measured against the whole frame, which
    /// they cover; a card against the rows it is given.
    #[must_use]
    pub fn pane_fits(&self, room: u16) -> bool {
        if self.cols < 12 {
            return false;
        }
        if self.lightbox.is_some() || self.notes.draft.is_some() || self.notes.pane.is_some() {
            return self.rows >= 5;
        }
        if self.menu.is_some() {
            return self.rows >= 3;
        }
        if self.help.is_none()
            && let Some(selected) = self.settings
        {
            let rows = settings_rows(self);
            let (w, h) = crate::layout::panel_size(self.cols, room, 60, rows.len() as u16 + 3);
            let inner = usize::from(h.saturating_sub(2)).saturating_sub(usize::from(h >= 10));
            return room >= 4
                && rows.get(selected).is_some_and(|row| {
                    crate::layout::setting_lines(row, w.saturating_sub(2)).len() <= inner
                });
        }
        let picker_only = self.help.is_none()
            && self.outline.is_none()
            && self.mark_list.is_none()
            && self.backlinks.is_none()
            && self.forward.is_none()
            && !self.info;
        if picker_only
            && self
                .home()
                .is_some_and(|h| h.mode == crate::home::HomeMode::Picker)
        {
            return room >= 4;
        }
        room >= 3
    }

    /// Keep decoration out of scarce reading columns. A one-cell margin still
    /// carries bookmarks and the code cursor in ordinary split panes.
    #[must_use]
    pub const fn side_pad(cols: u16) -> u16 {
        if cols < 20 {
            0
        } else if cols < 60 {
            1
        } else {
            PAD_LEFT
        }
    }

    /// A short window borrows the hint row without changing its saved setting.
    #[must_use]
    pub const fn show_hints(rows: u16, wanted: bool) -> bool {
        wanted && rows >= 8
    }

    /// The rows above the status row and the footer. Those two rows hold
    /// `≡` and the lamp, which stay live while a pane is up — a card drawn
    /// through them hid both and left fragments of the status text either
    /// side of its border.
    #[must_use]
    pub const fn pane_rows_of(rows: u16, hints: bool) -> u16 {
        rows.saturating_sub(if Self::show_hints(rows, hints) { 2 } else { 1 })
    }

    /// What a setting's save came to, said where the reader is looking: a
    /// preference changed with a config that cannot be written applies for
    /// the session and used to say nothing, while the settings pane went on
    /// reading `saved in …`. `None` is no config folder to write to (tests).
    pub fn keep_setting(&mut self, save: impl FnOnce(&Path, &Self) -> std::io::Result<()>) {
        let saved = self.config_dir.as_deref().map(|dir| save(dir, self));
        self.setting_kept(saved);
    }

    /// [`Self::keep_setting`]'s other half, for a save made elsewhere.
    pub fn setting_kept(&mut self, saved: Option<std::io::Result<()>>) {
        match saved {
            Some(Err(e)) => {
                self.setting_unsaved = true;
                self.set_note(format!("not saved, so only until you quit: {e}"));
            }
            Some(Ok(())) => self.setting_unsaved = false,
            None => {}
        }
    }

    /// The rows the open menu may cover: those above the status row and the
    /// hint row when the whole menu fits there, else the whole frame — a
    /// menu that has to scroll more is worse than a covered row. Paint, the
    /// scroll window and the resize path all ask this.
    #[must_use]
    pub fn menu_rows(&self) -> u16 {
        let above = Self::pane_rows_of(self.rows, self.hints);
        match &self.menu {
            Some(m) if m.items.len() + 2 <= usize::from(above) => above,
            _ => self.rows,
        }
    }

    /// The rows the open pane may cover: [`Self::pane_rows_of`] — unless
    /// the pane cannot show its choices there, when it takes the whole
    /// frame as it always did (a short window: help at three rows, a
    /// wrapped setting at six). A card with no room for its own rows is
    /// worth more than the chrome under it, and its `×` stays. Paint
    /// ([`crate::render`]'s pane area) and [`Self::blocked_pane`] both ask
    /// this, so they cannot disagree about where a pane is.
    #[must_use]
    pub fn pane_rows(&self) -> u16 {
        let above = Self::pane_rows_of(self.rows, self.hints);
        if self.pane_fits(above) {
            above
        } else {
            self.rows
        }
    }

    /// Shared geometry for the information card's paint and scroll limit.
    #[must_use]
    pub fn info_size(&self) -> (u16, u16) {
        crate::layout::panel_size(
            self.cols,
            self.pane_rows(),
            56,
            u16::try_from(self.info_rows().len())
                .unwrap_or(u16::MAX)
                .saturating_add(2),
        )
    }

    /// Every field remains readable by wrapping and scrolling the card.
    #[must_use]
    pub fn info_lines(&self) -> Vec<String> {
        let width = self.info_size().0.saturating_sub(2).max(1);
        self.info_rows()
            .into_iter()
            .flat_map(|(label, value)| {
                crate::layout::wrap_ui_text(&format!("{label}: {value}"), width)
            })
            .collect()
    }

    /// The text area: `(prose width, bleed width, height)`. One column is
    /// reserved for the scrollbar and one row for the status line.
    ///
    /// **Two budgets, both derived.** Prose wraps at the first — the reading
    /// measure — while a block whose content has an intrinsic width of its own
    /// (table, code, math, image) may use the second. Neither is stored: both
    /// are pure functions of `(cols, max_width)`, recomputed on every resize,
    /// so the one authoritative coordinate space is undisturbed and a search
    /// hit found at 200 columns is the same byte at 90.
    ///
    /// `render.rs` **must** derive its rects from this, or layout and paint
    /// disagree about how much room the text has and wrapping goes wrong.
    #[must_use]
    pub const fn text_size(
        cols: u16,
        rows: u16,
        footer: bool,
        band: bool,
        max_width: u16,
        gutter: u16,
    ) -> (u16, u16, u16) {
        // Status row always; the lamplight hint row only while showing.
        let chrome = if Self::show_hints(rows, footer) { 2 } else { 1 };
        let bleed = cols.saturating_sub(1 + 2 * Self::side_pad(cols) + gutter);
        (
            measure_of(bleed, max_width),
            bleed,
            rows.saturating_sub(
                chrome
                    + if rows < 12 {
                        0
                    } else {
                        Self::top_chrome(band) + PAD_BOTTOM
                    },
            ),
        )
    }

    /// Rows above the text: the breadcrumb band (crumb + rule) or the plain
    /// pad. The vertical twin of the margin logic in [`Self::text_x`].
    #[must_use]
    pub const fn top_chrome(band: bool) -> u16 {
        if band { 2 } else { PAD_TOP }
    }

    /// The band shows when wanted, headings exist, and the window has room.
    #[must_use]
    pub const fn band(&self) -> bool {
        self.breadcrumb && self.has_headings && self.rows >= 12
    }

    /// The text area's top row, in absolute terminal cells.
    ///
    /// Paint and hit-testing both come through here, exactly like
    /// [`Self::text_x`] — if they ever stop, a click lands one row off and
    /// no frame test will notice.
    #[must_use]
    pub const fn text_y(&self) -> u16 {
        if self.rows < 12 {
            0
        } else {
            Self::top_chrome(self.band())
        }
    }

    /// The prose column's left edge, in absolute terminal cells.
    ///
    /// [`Self::side_pad`] sets the minimum margin: past the measure the
    /// margin grows to absorb the excess, so the text stays
    /// centred on the full area's axis instead of hugging the left wall.
    ///
    /// Hit-testing and paint both come through here. If they ever stop doing
    /// so, a click lands on the wrong byte and no frame test will notice.
    #[must_use]
    pub const fn text_x(cols: u16, max_width: u16, gutter: u16) -> u16 {
        let bleed = cols.saturating_sub(1 + 2 * Self::side_pad(cols) + gutter);
        Self::side_pad(cols)
            + gutter
            + crate::layout::measure_inset(bleed, measure_of(bleed, max_width))
    }

    /// Columns reserved on the left for the margin outline.
    ///
    /// Zero unless the reader asked for it (`outline_margin`), the document
    /// has headings to show, and the terminal can spare the columns —
    /// **the measure is the point of the reading desk, so the gutter folds
    /// away rather than squeezing it.**
    #[must_use]
    pub fn gutter_w(&self) -> u16 {
        if !self.outline_margin || !self.has_headings {
            return 0;
        }
        let bleed = self.cols.saturating_sub(1 + PAD_LEFT + PAD_RIGHT);
        let measure = measure_of(bleed, self.max_width);
        if bleed.saturating_sub(measure) >= GUTTER_W + 4 {
            GUTTER_W
        } else {
            0
        }
    }

    #[must_use]
    #[allow(clippy::too_many_lines)] // one field per line; splitting it hides none
    pub fn new(path: String, doc: Document, cols: u16, rows: u16) -> Self {
        let has_headings = doc
            .nodes
            .iter()
            .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. }));
        // A placeholder: `lay_out_new_document` below builds the real one
        // once the fields it reads are set. This used to be a full height
        // pass over `doc` that was thrown away a few lines later — on a
        // 52 MB document, a second of the open spent on nothing.
        let layout = Layout::with_measure(&Document::parse(""), 1, 1, HashMap::new(), false);
        let mut app = Self {
            screen: Screen::Reader,
            doc,
            matches: None,
            search_history: RecentSearches::default(),
            layout,
            view: ViewState::new(),
            mode: Mode::Normal,
            path,
            file: None,
            streaming: false,
            pipe_stop: None,
            pipe_stop_unseen: false,
            backlinks: None,
            forward: None,
            mark_list: None,
            notes: crate::annotation_state::Notes::default(),
            outline_margin: false,
            hyphenate: true,
            marks: Vec::new(),
            marks_loaded: Vec::new(),
            reload_hold: None,
            diff_ok: false,
            diff_forced: None,
            following: false,
            code_focus: None,
            piped: None,
            piped_notes: Vec::new(),
            piped_marks: Vec::new(),
            piped_folds: Vec::new(),
            breadcrumb: true,
            has_headings,
            folded: std::collections::HashSet::new(),
            folded_details: std::collections::BTreeSet::new(),
            history: Vec::new(),
            selected_link: None,
            image_dims: HashMap::new(),
            wiki: HashMap::new(),
            diagram_art: HashMap::new(),
            diagram_refused: HashMap::new(),
            math_art: HashMap::new(),
            show_rendered: true,
            font_px: (8, 16),
            note: None,
            library_root: None,
            pending_open: None,
            config_dir: None,
            launch_dir: None,
            results_root: None,
            tags: crate::tags::Request::Idle,
            tags_focus: None,
            changed: Vec::new(),
            change_base: None,
            sibling: None,
            peek: None,
            footnote_marks: Vec::new(),
            card_tags: Vec::new(),
            dead_links: std::collections::HashSet::new(),
            link_files: HashMap::new(),
            step_cursor: None,
            task_counts: (0, 0),
            desks: Vec::new(),
            on_desk: None,
            future: Vec::new(),
            state_dir: None,
            wrap_tables: false,
            table_offsets: HashMap::new(),
            hints: true,
            help: None,
            lightbox: None,
            image_errors: HashMap::new(),
            image_outside: HashMap::new(),
            image_consent: std::collections::HashSet::new(),
            image_plan: 0,
            outline: None,
            menu: None,
            hover: None,
            goto_home: None,
            first_run: false,
            theme_cycle: false,
            info: false,
            info_scroll: 0,
            info_links: None,
            focus: false,
            auto_read: false,
            mtime: None,
            selection: None,
            sel_anchor: None,
            setting_unsaved: false,
            click_fold: None,
            clipboard: None,
            home_stash: None,
            cols,
            rows,
            words: 0,
            max_width: config::DEFAULT_MEASURE,
            image_kind: None,
            settings: None,
            titles: false,
            preview: true,
            theme_name: "terminal",
        };
        // Math art is pure computation over the document -- no config, no
        // filesystem -- so the constructor may do it, and every entry point
        // (new, open_path, reload) then has art without a special case.
        app.rebuild_math_art();
        app.words = word_count(&app.doc.text);
        app.lay_out_new_document();
        app
    }

    /// Put a freshly parsed document on screen under the settings already in
    /// place, laying it out ONCE.
    ///
    /// For an entry point that has to apply the config before the document
    /// can be laid out correctly: `App::new(.., doc, ..)` followed by the
    /// config and an `on_resize` laid a 52 MB document out twice, a second
    /// or more each, before the first frame. Construct with an empty
    /// document, configure, then hand the real one over here.
    pub fn show_document(&mut self, doc: Document) {
        self.doc = doc;
        self.table_offsets.clear();
        self.forget_derived_state();
        self.has_headings = self
            .doc
            .nodes
            .iter()
            .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. }));
        self.rebuild_math_art();
        self.words = word_count(&self.doc.text);
        self.view = ViewState::new();
        self.lay_out_new_document();
    }

    /// Start on the home screen. `cached` is painted immediately; the caller
    /// starts the live walk.
    #[must_use]
    pub fn new_home(root: PathBuf, cached: Vec<Entry>, cols: u16, rows: u16) -> Self {
        let mut app = Self::new(String::new(), Document::parse(""), cols, rows);
        app.screen = Screen::Home(Box::new(Home::new(root, cached)));
        app
    }

    #[must_use]
    pub fn is_home(&self) -> bool {
        matches!(self.screen, Screen::Home(_))
    }

    #[must_use]
    pub fn home(&self) -> Option<&Home> {
        match &self.screen {
            Screen::Home(h) => Some(h),
            Screen::Reader => None,
        }
    }

    /// Put a one-shot note where the CURRENT screen's status bar reads it.
    ///
    /// The reader paints `App::note`; the home screen paints `Home::note`.
    /// A note written to the wrong one is invisible — which is exactly how
    /// the theme name failed to appear when cycling on the home screen.
    pub fn set_note(&mut self, note: String) {
        if let Some(h) = self.home_mut() {
            h.note = Some(note);
        } else {
            self.note = Some(note);
        }
    }

    pub fn home_mut(&mut self) -> Option<&mut Home> {
        match &mut self.screen {
            Screen::Home(h) => Some(h),
            Screen::Reader => None,
        }
    }

    /// The file list wherever it is: in front, or put aside behind a
    /// document. A preference changed while reading is the list's too, and
    /// the list that comes back on `q` is the one that was put aside.
    fn home_anywhere_mut(&mut self) -> Option<&mut Home> {
        match &mut self.screen {
            Screen::Home(h) => Some(h),
            Screen::Reader => self.home_stash.as_deref_mut(),
        }
    }

    /// Persist the current reading position — anchor 0 clears the entry.
    /// Quietly does nothing without a state dir (tests) or a file (home).
    fn save_position(&self) {
        if let (Some(dir), Some(file)) = (self.state_dir.as_deref(), self.file.as_deref()) {
            // Which sections were left collapsed goes with the position:
            // both are "how this document was when it was put down".
            let _ = crate::state::save_folds_in(dir, file, &self.fold_keys());
            // The progress numbers are the status bar's own, saved alongside
            // so the home screen can show them without opening the file.
            // The place, not the display byte: see `state::Place`. The top
            // of the file is the default, so it is not remembered at all.
            let place = (self.view.anchor > 0)
                .then(|| crate::state::Place::kept(&self.doc, DocByte(self.view.anchor)));
            let _ = crate::state::save_position_in(
                dir,
                file,
                place,
                self.permille(),
                u32::try_from(self.words).unwrap_or(u32::MAX),
            );
        }
    }

    /// How far through the document, in permille — the percentage the status
    /// bar shows, at a resolution worth persisting.
    #[must_use]
    pub fn permille(&self) -> u16 {
        let max = self.layout.max_scroll(self.text_h());
        if max == 0 {
            return 1000;
        }
        let frac = f64::from(self.view.scroll_row.min(max)) / f64::from(max);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let p = (frac * 1000.0).round() as u16;
        p.min(1000)
    }

    /// Persist the bookmark list. Inert for a piped document, which has no
    /// path to key on — the same contract position saving already has.
    ///
    /// **Merged with the file, not written over it.** Another carrel may
    /// have this document open: its bookmarks are on disk and not in
    /// `marks`, and replacing the line erased them. So the list is read
    /// again here and merged three ways against `marks_loaded`, what this
    /// session last saw on disk (`state::merge3`) — in blocks of the open
    /// document, which is what a mark is, with all three lists placed in it
    /// by the one rule. `marks` comes back holding the other reader's too.
    ///
    /// An error leaves `marks` as the reader made them and `marks_loaded`
    /// as it was, so the next save tries the same changes again.
    fn save_marks(&mut self) -> std::io::Result<()> {
        // A document with no file (a pipe, a generated page) keeps its
        // bookmarks in memory by design. A FILE with nowhere to save them —
        // no home directory to keep state under — is a save that failed,
        // and said `bookmark 1 of 1` as if it had not.
        let Some(file) = self.file.clone() else {
            return Ok(());
        };
        let Some(dir) = self.state_dir.clone() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "there is no folder to keep them in",
            ));
        };
        let base = self.blocks_of(&self.marks_loaded);
        let mut merged = Vec::new();
        let written = crate::state::sync_marks_in(&dir, &file, |disk| {
            // Where each place on disk is in THIS parse — which decides
            // only whether it stays. One that stays is written back as it
            // was: another reader may have set it in a newer text than
            // this one has loaded yet, and a place re-made from this parse
            // would move it to whatever paragraph stood there before.
            let at: Vec<Vec<u32>> = disk
                .iter()
                .map(|p| self.blocks_of(std::slice::from_ref(p)))
                .collect();
            let on_disk: Vec<u32> = at.iter().flatten().copied().collect();
            merged = crate::state::merge3(&base, &self.marks, &on_disk);
            merged.sort_unstable();
            // (A place from before places kept their block's text has
            // nothing to find it by in any other parse; that one is
            // re-made here, which is how an old file is brought forward.)
            let mut out: Vec<crate::state::Place> = disk
                .iter()
                .zip(&at)
                .filter_map(|(p, b)| {
                    let m = *b.iter().find(|m| merged.contains(m))?;
                    Some(match p {
                        crate::state::Place::Src { block: Some(_), .. } => *p,
                        _ => crate::state::Place::kept(&self.doc, DocByte(m)),
                    })
                })
                .collect();
            // And this session's own: a place for each block nothing on
            // disk already names.
            out.extend(
                merged
                    .iter()
                    .filter(|m| !on_disk.contains(m))
                    .map(|&m| crate::state::Place::kept(&self.doc, DocByte(m))),
            );
            out
        })?;
        self.marks = merged;
        self.marks_loaded = written;
        Ok(())
    }

    /// The saved bookmarks whose block is not in the text on screen, and
    /// the marks that stand in for them here.
    ///
    /// Another reader set them in a version of the file this one has not
    /// loaded yet (or the file was emptied under this one). Each shows
    /// where its source byte falls, which is some other paragraph, so
    /// carrying THAT paragraph's mark into the next parse by its content
    /// would make the stand-in permanent — and the next `m` would then save
    /// the bookmark as cleared where it really is. A reload places these
    /// from the saved place instead, as opening the file would.
    fn marks_from_elsewhere(&self) -> (Vec<crate::state::Place>, Vec<u32>) {
        if self.file.is_none() {
            return (Vec::new(), Vec::new());
        }
        let (mut places, mut here, mut found) = (Vec::new(), Vec::new(), Vec::new());
        for p in &self.marks_loaded {
            let at = self.blocks_of(std::slice::from_ref(p));
            if p.finds_its_block(&self.doc) {
                found.extend(at);
            } else {
                places.push(*p);
                here.extend(at);
            }
        }
        // A block a place of its own also names keeps its mark by content.
        here.retain(|m| !found.contains(m));
        (places, here)
    }

    /// Bookmark the blocks `places` name in the open document, beside the
    /// marks already there.
    fn add_marks_at(&mut self, places: &[crate::state::Place]) {
        let at = self.blocks_of(places);
        self.marks.extend(at);
        self.marks.sort_unstable();
        self.marks.dedup();
    }

    /// Where each of `places` is a bookmark in the open document: the start
    /// of its block, each block once, in document order.
    fn blocks_of(&self, places: &[crate::state::Place]) -> Vec<u32> {
        if self.doc.block_count() == 0 {
            return Vec::new();
        }
        let mut marks: Vec<u32> = places
            .iter()
            .map(|p| {
                let b = self.doc.block_at_doc(p.resolve(&self.doc));
                self.doc.node_for_block(b).doc.start
            })
            .collect();
        marks.sort_unstable();
        marks.dedup();
        marks
    }

    /// Load the bookmark list for the open file. Called from
    /// [`Self::restore_position`], which every opener calls once `file` is
    /// the document being opened.
    ///
    /// A mark is a block start — the margin paints one where `marks` holds
    /// the block's first byte, and `m` clears the one it finds there — so a
    /// place that resolves inside a block, which a document edited since,
    /// or a core that flattens differently, can make it do, snaps back to
    /// the start of that block rather than becoming a mark nothing shows.
    fn load_marks(&mut self) {
        let places = match (self.state_dir.as_deref(), self.file.as_deref()) {
            (Some(dir), Some(file)) => crate::state::load_marks_in(dir, file),
            _ => Vec::new(),
        };
        self.set_marks_from(&places);
        self.marks_loaded = places;
    }

    /// The bookmarks as places in the current document — what is saved, and
    /// what carries them across a reload.
    fn mark_places(&self) -> Vec<crate::state::Place> {
        self.marks
            .iter()
            .map(|&m| crate::state::Place::kept(&self.doc, DocByte(m)))
            .collect()
    }

    /// Each bookmark as its block's content hash, which same-content block
    /// it is (the `k`th, for a repeated line), and its place as a fallback.
    ///
    /// Not the marks in `elsewhere`: those stand in for saved places this
    /// text does not have, and are placed again from the places themselves.
    fn mark_carriers(&self, elsewhere: &[u32]) -> Vec<(crate::state::Kept, crate::state::Place)> {
        if self.marks.is_empty() {
            return Vec::new();
        }
        let hashes = block_hashes(&self.doc);
        self.marks
            .iter()
            .filter(|m| !elsewhere.contains(m))
            .map(|&m| {
                let b = self.doc.block_at_doc(DocByte(m)).get();
                let h = hashes[b];
                let k = hashes[..b].iter().filter(|&&x| x == h).count();
                let kept = crate::state::Kept {
                    hash: h,
                    nth: u32::try_from(k).unwrap_or(u32::MAX),
                    off: 0,
                    prev: Some(b.checked_sub(1).map_or(crate::state::FIRST, |p| hashes[p])),
                    next: Some(hashes.get(b + 1).copied().unwrap_or(crate::state::FIRST)),
                };
                (kept, crate::state::Place::of(&self.doc, DocByte(m)))
            })
            .collect()
    }

    /// After a reload: each bookmark on the same block it was on, found by
    /// content; a block that is gone keeps its mark at its old place, snapped
    /// to whatever block is there now.
    /// Hold what this reload could not find, against the reader's anchor
    /// and marks as they now are; nothing to hold leaves no hold.
    fn arm_hold(
        &mut self,
        places: Vec<crate::state::Place>,
        carriers: Option<Vec<(crate::state::Kept, crate::state::Place)>>,
    ) {
        if !places.is_empty() || carriers.is_some() {
            self.reload_hold = Some(ReloadHold {
                places,
                carriers,
                anchor: self.view.anchor,
                marks: self.marks.clone(),
            });
        }
    }

    /// The selection a drag is building, ready to outlive a re-parse — a
    /// streaming pipe re-parses on every chunk, so without this nothing
    /// could be selected from `agent | carrel` while it ran.
    fn drag_carrier(&self) -> Option<DragCarrier> {
        let anchor = self.sel_anchor?;
        let sel = self.selection.clone();
        let far = sel
            .as_ref()
            .map_or(0, |s| s.end)
            .max(anchor.1)
            .max(anchor.0) as usize;
        let prefix = self
            .doc
            .text
            .get(..far.min(self.doc.text.len()))?
            .to_owned();
        let at = |b: u32| crate::state::Place::kept(&self.doc, DocByte(b));
        // An end is exclusive: at a paragraph's end it is the separator,
        // which belongs to the NEXT block, and a drag was dropped when a
        // paragraph it never touched changed. Keep the last character it
        // holds, by its first byte: the byte before the end is inside a
        // character of several bytes, and a place there comes back cut.
        let tail = |start: u32, end: u32| -> u32 {
            if end <= start {
                return 0;
            }
            let text = &self.doc.text;
            let end = (end as usize).min(text.len());
            let mut first = end.saturating_sub(1);
            while first > 0 && !text.is_char_boundary(first) {
                first -= 1;
            }
            (end - first) as u32
        };
        let last = |start: u32, end: u32| at(end - tail(start, end));
        let (s0, s1) = sel
            .as_ref()
            .map_or((anchor.0, anchor.1), |s| (s.start, s.end));
        Some(DragCarrier {
            prefix,
            anchor,
            selection: sel,
            places: [at(anchor.0), last(anchor.0, anchor.1), at(s0), last(s0, s1)],
            ends: [tail(anchor.0, anchor.1), tail(s0, s1)],
        })
    }

    /// Put a carried drag back: as it was when the text up to it is
    /// unchanged (an append), else each end where its kept place finds it,
    /// and dropped — as before — when an end's text is gone.
    fn carry_drag(&mut self, drag: Option<DragCarrier>) {
        let Some(d) = drag else { return };
        if self.doc.text.starts_with(&d.prefix) {
            self.sel_anchor = Some(d.anchor);
            self.selection = d.selection;
            return;
        }
        if !d.places.iter().all(|p| p.finds_its_block(&self.doc)) {
            return;
        }
        let [a0, a1, s0, s1] = d.places.map(|p| p.resolve(&self.doc).0);
        let (a1, s1) = (a1 + d.ends[0], s1 + d.ends[1]);
        // The same character, so the same length — but never a cut one.
        let text = &self.doc.text;
        if [a0, a1, s0, s1]
            .iter()
            .any(|&b| !text.is_char_boundary(b as usize))
        {
            return;
        }
        self.sel_anchor = Some((a0, a1));
        self.selection = d.selection.map(|_| s0.min(s1)..s0.max(s1));
    }

    /// Put the bookmarks in a freshly parsed document: the held ones when
    /// a reload is holding some, else the ones the last document had.
    /// Whether every one was found.
    fn marks_after_reload(
        &mut self,
        held: Option<&[(crate::state::Kept, crate::state::Place)]>,
        fresh: &[(crate::state::Kept, crate::state::Place)],
        had_no_blocks: bool,
    ) -> bool {
        match held {
            Some(carriers) if self.carry_marks(carriers) => true,
            // A document with no blocks carries no marks, which is not the
            // same as finding them: emptied twice before it was rewritten,
            // the file dropped every bookmark at the second empty read.
            Some(_) if fresh.is_empty() => {
                self.carry_marks(fresh);
                false
            }
            // A file OPENED while it had no blocks never showed its saved
            // bookmarks, so there is nothing to carry and nothing held;
            // they are placed now that there is somewhere to put them.
            // Left unplaced, the next `m` saved a list without them.
            None if had_no_blocks && self.file.is_some() => {
                self.marks = self.blocks_of(&self.marks_loaded);
                true
            }
            _ => self.carry_marks(fresh),
        }
    }

    /// Whether every mark's block was found; `false` when one stood in at
    /// its old place instead.
    fn carry_marks(&mut self, carriers: &[(crate::state::Kept, crate::state::Place)]) -> bool {
        if carriers.is_empty() || self.doc.block_count() == 0 {
            self.marks.clear();
            return carriers.is_empty();
        }
        let mut all = true;
        let hashes = block_hashes(&self.doc);
        let mut marks: Vec<u32> = carriers
            .iter()
            .map(|&(kept, place)| {
                // The rule a saved place is found again by (`state::pick`):
                // the copy with the same block before it, and the old place
                // where the block itself is gone.
                let b = crate::state::pick(&hashes, kept).map_or_else(
                    || {
                        all = false;
                        self.doc.block_at_doc(place.resolve(&self.doc))
                    },
                    |i| BlockIdx(i as u32),
                );
                self.doc.node_for_block(b).doc.start
            })
            .collect();
        marks.sort_unstable();
        marks.dedup();
        self.marks = marks;
        all
    }

    /// Put the bookmarks at `places` in the current document, each snapped
    /// to the start of its block. A document with no blocks at all — an
    /// empty file, or one holding only a link definition or a comment, which
    /// a bookmarked file can become when it is rewritten — has nowhere to
    /// put one, and keeps none.
    fn set_marks_from(&mut self, places: &[crate::state::Place]) {
        self.marks = self.blocks_of(places);
    }

    /// Load a document and switch to the reader.
    ///
    /// Neutral about history — the caller decides whether this navigation is
    /// worth remembering, so `Back` itself can reuse it without double-pushing.
    /// A home screen left behind is stashed so `q` can restore it whole.
    /// It saves the outgoing file's reading position and restores the
    /// incoming one — callers that reposition afterwards (history anchors,
    /// fragment jumps) run later and simply win.
    pub fn open_path(&mut self, path: &Path) -> std::io::Result<()> {
        // A note being written is anchored in THIS text and exists nowhere
        // else; leaving would drop it. Refused here, at the exit, rather
        // than trusted to every caller (`close_document_panes`).
        if self.notes.draft.is_some() {
            self.note = Some(LEAVE_WITH_DRAFT.into());
            return Err(std::io::Error::other(LEAVE_WITH_DRAFT));
        }
        self.save_position();
        // Before the read, so a write that lands during it shows up as a
        // change on the reloader's first look rather than being missed.
        let loaded = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let (src, replaced) = read_document_counting(path)?;
        self.stash_pathless_state();
        // A `.md` file is never sniffed; `.diff`/`.patch` always are. Set
        // before parsing, because `parse_adapting` reads it.
        self.diff_ok = self.diff_forced.unwrap_or_else(|| {
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("diff" | "patch")
            )
        });
        self.mtime = loaded;
        self.table_offsets.clear();
        self.reload_hold = None; // another document's
        self.doc = self.parse_adapting(&src);
        self.matches = None;
        self.forward = None;
        self.mode = Mode::Normal;
        self.view = ViewState::new();
        self.path = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.file = Some(path.to_path_buf());
        self.on_desk = None;
        // Carrel parses whatever it is handed as markdown, and never checked
        // the extension — so `notes.txt` opened silently while the home
        // screen, which lists only `.md`/`.markdown`, pretended it was not
        // there. Say which it is doing rather than leaving the reader to
        // wonder why their plain text grew headings.
        self.note = replaced_note(replaced).or_else(|| non_markdown_note(path));
        self.results_root = None;
        self.forget_derived_state();
        // A different document: the panes that answered questions about the
        // one we are leaving would otherwise keep answering them.
        self.close_document_panes();
        self.rebuild_math_art();
        self.words = word_count(&self.doc.text);
        self.has_headings = self
            .doc
            .nodes
            .iter()
            .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. }));
        self.lay_out_new_document();
        if let Screen::Home(h) = std::mem::replace(&mut self.screen, Screen::Reader) {
            self.home_stash = Some(h);
        }
        self.resolve_wikilinks();
        self.find_dead_links();
        self.restore_position();
        crate::annotation_state::load(self);
        Ok(())
    }

    /// Read the home screen's search hits as a document: a section per file
    /// with a link per match, on the same machinery that reads a diff — so
    /// the outline, folding, breadcrumb, links and in-document search all
    /// work on results with no new code paths.
    ///
    /// The document is pathless, like a pipe: no position persists and no
    /// reload watches it. Its links resolve against `root` through
    /// [`Self::results_root`], never against the working directory. It is
    /// kept as a [`Desk`], so `Back` from a hit returns to the results.
    pub fn open_results(
        &mut self,
        root: &Path,
        query: &str,
        hits: &[crate::grep::Hit],
        capped: bool,
    ) {
        self.open_desk(Desk {
            root: root.to_path_buf(),
            label: format!("search: {query}"),
            src: crate::grep::render_results(root, query, hits, capped),
            ..Desk::default()
        });
    }

    /// Read the folder's frontmatter tags as a document: a section per tag,
    /// a link per document that carries it (`tags.rs`).
    ///
    /// Opened **collapsed** when it is longer than the window, so what the
    /// reader sees first is the list of tags with their counts and a tag
    /// expands into its documents on a click — a tag browser, built out of
    /// collapsing rather than out of a new pane.
    pub fn open_tags(&mut self, root: &Path, index: &crate::tags::Index) {
        self.open_desk(Desk {
            root: root.to_path_buf(),
            label: "tags".into(),
            src: crate::tags::render(root, index),
            ..Desk::default()
        });
        if self.layout.total_rows() > u32::from(self.text_h()) {
            self.folded = self
                .doc
                .nodes
                .iter()
                .filter(|n| matches!(n.kind, carrel_core::NodeKind::Heading { level: 2 }))
                .map(|n| n.id)
                .collect();
            self.relayout();
        }
    }

    /// Open a generated document and keep it to come back to. The same page
    /// opened twice is one desk, so asking for tags again and again does not
    /// keep a copy per asking.
    fn open_desk(&mut self, desk: Desk) {
        if let Some(i) = self
            .desks
            .iter()
            .position(|d| d.label == desk.label && d.root == desk.root && d.src == desk.src)
        {
            self.reopen_desk(i, Place::Legacy(0));
            return;
        }
        self.open_generated(&desk.root, desk.label.clone(), &desk.src);
        self.desks.push(desk);
        self.on_desk = Some(self.desks.len() - 1);
    }

    /// Would asking for the tags page read anything? The one predicate
    /// `request_tags` refuses by and the menus offer `Tags` by.
    #[must_use]
    pub fn tags_readable(&self) -> bool {
        let empty = self
            .home()
            .is_some_and(|h| h.entries.is_empty() && !h.scanning);
        !empty && self.tags_root().is_some()
    }

    /// The folder a tags page is about: the file list's, when there is one
    /// in front or behind, else the folder this reading session is rooted at.
    #[must_use]
    pub fn tags_root(&self) -> Option<PathBuf> {
        self.library_root().map(Path::to_path_buf)
    }

    /// Open the tags page AT a tag: its section expanded and at the top.
    /// The page's sections are in [`crate::tags::groups`]' order, so the
    /// n-th group is the n-th heading below the page's title.
    fn focus_tag(&mut self, index: &crate::tags::Index, tag: &str) {
        let wanted = crate::tags::key(tag);
        let Some(n) = crate::tags::groups(index)
            .iter()
            .position(|g| crate::tags::key(&g.name) == wanted)
        else {
            // The document the tag was clicked in is not one of the ones
            // listed (it is ignored, or outside the folder), and nothing
            // that is listed shares the tag. Say so, rather than open a
            // page that silently has no such section.
            self.note = Some(format!("no listed document is tagged {tag}"));
            return;
        };
        let Some((id, at)) = self
            .doc
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, NodeKind::Heading { level } if level >= 2))
            .nth(n)
            .map(|n| (n.id, n.doc.start))
        else {
            return;
        };
        // Its own fold only: `reveal_byte` below opens the parents a nested
        // tag's heading sits inside, as it does for every jump.
        if self.folded.remove(&id) {
            self.relayout();
        }
        let h = self.text_h();
        self.reveal_byte(at, h, Where::Top);
    }

    /// The name a history entry has when it is a generated page.
    #[must_use]
    pub fn desk_label(&self, entry: &Path) -> Option<&str> {
        let desk = self.desks.get(desk_index(entry)?)?;
        Some(desk.label.as_str())
    }

    /// `Self::location`'s path, for something that only needs to know
    /// which document this is.
    #[must_use]
    pub fn location_path(&self) -> Option<PathBuf> {
        if self.is_home() {
            return None;
        }
        if let Some(file) = &self.file {
            return Some(file.clone());
        }
        if let Some(i) = self.on_desk {
            return Some(desk_entry(i));
        }
        self.showing_pipe().then(|| PathBuf::from("(stdin)"))
    }

    /// What closes the pane that is up, exactly as its own key would: the
    /// action its Esc (or its own opener) runs.
    ///
    /// `None` when nothing is up — and while a note is being WRITTEN: the
    /// draft is the one pane holding work that exists nowhere else, so
    /// neither a click beside it nor another pane's opener may throw it
    /// away. Only its own keys (save, or Esc on purpose) end it.
    #[must_use]
    pub fn pane_closer(&self) -> Option<Action> {
        Some(match self.pane()? {
            Pane::Notes if self.notes.draft.is_some() => return None,
            Pane::Lightbox | Pane::Notes => Action::Dismiss,
            Pane::Menu => Action::MenuClose,
            Pane::Help => Action::HelpToggle,
            Pane::Settings => Action::SettingsToggle,
            Pane::Outline => Action::OutlineToggle,
            Pane::Marks => Action::MarkListToggle,
            Pane::Backlinks => Action::BacklinksToggle,
            Pane::Forward => Action::ForwardToggle,
            Pane::Info => Action::InfoToggle,
            // Esc's answer: the prompt goes and the view returns to where
            // the search began. A click beside a menu dismisses it without
            // acting; a click beside the prompt does the same.
            Pane::Search => Action::SearchKey(SearchKey::Cancel),
            Pane::Picker => Action::PickerCancel,
        })
    }

    /// Is anything drawn over the document — a pane, a menu, a prompt?
    /// While one is, the pointer is on IT, whatever text is underneath.
    #[must_use]
    pub fn covered(&self) -> bool {
        self.pane().is_some() || self.peek.is_some() || self.is_home()
    }

    /// The one modal thing that owns the screen, if any.
    ///
    /// **At most one is ever up.** `update` replaces it with, or refuses,
    /// every opener of a different pane while this answers `Some` (see
    /// [`Pane::opened_by`] and `refuses`),
    /// `key_action` dispatches on it, and the painter draws only it — so
    /// what is on top, what the keys reach and what the pointer reaches are
    /// one answer, not three lists that drift. They were three, and `I`
    /// then `h` drew the info card over the help sheet that held the keys.
    ///
    /// The order only matters for a state built by hand around `update`;
    /// it follows the old key-dispatch precedence.
    #[must_use]
    pub fn pane(&self) -> Option<Pane> {
        Some(if self.lightbox.is_some() {
            Pane::Lightbox
        } else if self.notes.draft.is_some() || self.notes.pane.is_some() {
            Pane::Notes
        } else if self.menu.is_some() {
            Pane::Menu
        } else if self.help.is_some() {
            Pane::Help
        } else if self.backlinks.is_some() {
            Pane::Backlinks
        } else if self.forward.is_some() {
            Pane::Forward
        } else if self.settings.is_some() {
            Pane::Settings
        } else if self.mark_list.is_some() {
            Pane::Marks
        } else if self.outline.is_some() {
            Pane::Outline
        } else if self.info {
            Pane::Info
        } else if self.searching() {
            Pane::Search
        } else if self
            .home()
            .is_some_and(|h| h.mode == crate::home::HomeMode::Picker)
        {
            Pane::Picker
        } else {
            return None;
        })
    }

    /// The link under the pointer, if the pointer is on the document and on
    /// one. Derived from the hover cell every time it is asked, so a scroll
    /// under a still pointer changes the answer by itself.
    #[must_use]
    pub fn hovered_link(&self) -> Option<LinkId> {
        if self.covered() {
            return None;
        }
        let (col, row) = self.hover?;
        let (byte, _) = self.doc_span_at(col, row)?;
        let block = self.doc.block_at_doc(DocByte(byte));
        self.doc
            .node_for_block(block)
            .inlines
            .iter()
            .find(|i| i.link.is_some() && i.doc.contains(&byte))
            .and_then(|i| i.link)
    }

    /// `(done, total)` task-list items in the open document. Counted when
    /// the document arrives, like `words`: it is on the status row every
    /// frame and a checklist does not change while it is being read.
    #[must_use]
    pub fn task_counts(&self) -> (u32, u32) {
        self.task_counts
    }

    /// Where the reader is, as a history entry. Every departure uses the
    /// same identity: a file, a retained page, or the pipe currently shown.
    fn location(&self) -> Option<(PathBuf, Place)> {
        self.location_path()
            .map(|path| (path, Place::kept(&self.doc, DocByte(self.view.anchor))))
    }

    /// Pathless documents keep reading state in this session, never on disk.
    /// A pipe may grow while away, so its marks and folds use stable places
    /// and names; a retained generated page has exactly the same source.
    fn stash_pathless_state(&mut self) {
        if self.showing_pipe() {
            self.piped_notes.clone_from(&self.notes.entries);
            self.piped_marks = self.mark_places();
            self.piped_folds = self.fold_keys();
        } else if let Some(i) = self.on_desk
            && let Some(desk) = self.desks.get_mut(i)
        {
            desk.notes.clone_from(&self.notes.entries);
            desk.marks.clone_from(&self.marks);
            desk.folded.clone_from(&self.folded);
            desk.folded_details.clone_from(&self.folded_details);
        }
    }

    /// Is the document on screen the pipe itself? Not merely "no file": a
    /// generated page and the welcome page are pathless too, and a chunk
    /// that lands while one of them is up belongs to the pipe behind it.
    #[must_use]
    pub fn showing_pipe(&self) -> bool {
        self.file.is_none()
            && self.on_desk.is_none()
            && self.piped.is_some()
            && self.path.starts_with("(stdin")
    }

    /// The name a piped document goes by: still arriving, cut at a limit,
    /// or whole.
    #[must_use]
    pub fn pipe_label(&self) -> String {
        if self.streaming {
            "(stdin — streaming…)".into()
        } else if let Some(stop) = self.pipe_stop {
            format!("(stdin — first {})", stop.amount())
        } else {
            "(stdin)".into()
        }
    }

    /// The pipe is on screen: say it was cut, once, if that has not been
    /// said where the reader could see it.
    pub fn announce_pipe_stop(&mut self) {
        if let Some(stop) = self.pipe_stop.filter(|_| self.pipe_stop_unseen) {
            self.pipe_stop_unseen = false;
            self.set_note(format!(
                "stopped reading at {} — the rest of the pipe was not read",
                stop.amount()
            ));
        }
    }

    /// Whether the document on screen is the still-arriving stdin stream.
    #[must_use]
    pub fn is_live_pipe(&self) -> bool {
        self.streaming && self.showing_pipe()
    }

    /// Come back to a [`Desk`] the trail left behind, as it was left.
    fn reopen_desk(&mut self, i: usize, place: Place) -> bool {
        self.stash_pathless_state();
        let Some(desk) = self.desks.get(i).cloned() else {
            return false;
        };
        self.open_generated(&desk.root, desk.label.clone(), &desk.src);
        self.on_desk = Some(i);
        // The same source is the same parse, so the ids still name the same
        // headings — and the byte still names the same row.
        self.folded = desk.folded;
        self.folded_details = desk.folded_details;
        self.marks = desk.marks;
        self.notes.entries = desk.notes;
        self.relayout();
        self.land_on(place.resolve(&self.doc).0);
        true
    }

    /// Open markdown carrel generated itself. Pathless, like a pipe; its
    /// links resolve against `root`.
    fn open_generated(&mut self, root: &Path, label: String, src: &str) {
        self.save_position();
        self.stash_pathless_state();
        self.following = false;
        self.auto_read = false;
        // Generated markdown, never sniffed as a diff: it is already one.
        self.diff_ok = false;
        self.table_offsets.clear();
        self.reload_hold = None; // another document's
        self.doc = self.parse_adapting(src);
        // Start with no bookmarks from the outgoing page. A retained desk
        // restores its own after this fresh parse.
        self.marks.clear();
        self.mtime = None;
        self.matches = None;
        self.forward = None;
        self.mode = Mode::Normal;
        self.view = ViewState::new();
        self.path = label;
        self.file = None;
        self.on_desk = None;
        self.notes = crate::annotation_state::Notes::default();
        self.results_root = Some(root.to_path_buf());
        self.forget_derived_state();
        self.backlinks = None;
        self.mark_list = None;
        self.rebuild_math_art();
        self.words = word_count(&self.doc.text);
        self.has_headings = self
            .doc
            .nodes
            .iter()
            .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. }));
        self.lay_out_new_document();
        if let Screen::Home(h) = std::mem::replace(&mut self.screen, Screen::Reader) {
            self.home_stash = Some(h);
        }
        self.resolve_wikilinks();
        self.find_dead_links();
        self.count_info_links();
    }

    /// Open the built-in guide as a retained page, like search results.
    /// No file is watched or changed; heading jumps can return within it,
    /// and the caller can leave a history entry for the previous document.
    pub fn open_welcome(&mut self) {
        self.open_desk(Desk {
            // The built-in guide has no relative links and one identity,
            // regardless of which file's folder it was opened from.
            root: PathBuf::from("."),
            label: "how carrel works".into(),
            src: WELCOME.into(),
            ..Desk::default()
        });
    }

    /// Does following this link leave the library?
    ///
    /// A markdown file is untrusted input — a shared vault, a downloaded
    /// README — and `Path::join` with an absolute component discards the base
    /// entirely, so `[x](/etc/passwd)` needed no `..` at all to read it. The
    /// README states in bold that carrel "reads only the directory you point
    /// it at"; this is the half of that claim that was not being kept.
    ///
    /// Both paths are canonicalized, so a symlink pointing out of the tree is
    /// caught too. A target that cannot be canonicalized does not exist, and
    /// the open that follows reports that itself.
    #[must_use]
    pub fn escapes_library(&self, target: &Path) -> bool {
        self.library_root()
            .is_some_and(|root| escapes_root(root, target))
    }

    /// The folder this session reads within, for links and images alike.
    ///
    /// The file list's root when there is one, in front or behind, because
    /// that is the folder the reader is browsing and it moves: Backspace,
    /// the folder picker and a favorite all change it. A copy taken at
    /// startup went stale on the first move, and every image in a document
    /// under the new root was refused as "outside this folder".
    #[must_use]
    pub fn library_root(&self) -> Option<&Path> {
        self.home()
            .or(self.home_stash.as_deref())
            .map(|h| h.root.as_path())
            .or(self.library_root.as_deref())
    }

    /// The second Enter on the same link: `true` once, then forgotten.
    fn confirmed_open(&mut self, id: LinkId, target: &Path) -> bool {
        matches!(self.pending_open.take(), Some((prev, ref path)) if prev == id && path == target)
    }

    /// Ask for a second Enter before leaving the library.
    fn ask_before_leaving(&mut self, id: LinkId, target: &Path) -> Outcome {
        self.note = Some(format!(
            "outside this folder — Enter again to open {}",
            target.display()
        ));
        self.pending_open = Some((id, target.to_path_buf()));
        Outcome::Redraw
    }

    /// Remember where we came from, dropping the oldest when the trail gets
    /// long. Going back a few hundred documents is a trail; going back ten
    /// thousand is a leak.
    fn push_history(&mut self, from: PathBuf, anchor: Place) {
        const HISTORY_CAP: usize = 256;
        // A new departure: the way forward that `Back` left is gone.
        self.future.clear();
        // Repeated `%` between the same two points would otherwise push a
        // duplicate per press.
        if self
            .history
            .last()
            .is_some_and(|e| *e == (from.clone(), anchor))
        {
            return;
        }
        if self.history.len() >= HISTORY_CAP {
            self.history.remove(0);
        }
        self.history.push((from, anchor));
    }

    /// Put the view back on a place the trail remembered.
    ///
    /// The anchor is a doc byte, so the position returns through the same
    /// stable-viewport path as a resize — but the document may not be the
    /// one the byte was taken from. It may have been rewritten shorter, so
    /// the byte is held inside the text; and opening it restored the
    /// sections that were left collapsed, so the place is expanded to, like
    /// every other destination. Back used to land inside a collapsed
    /// section: the top of a document with the place it meant at no height.
    fn land_on(&mut self, anchor: u32) {
        // The height of the document landed ON, asked now: a caller's own
        // figure is from before the document changed, and one with a
        // heading bar has fewer text rows than one without — Back between
        // them rested a row or two past the last screenful.
        let h = self.text_h();
        self.following = false;
        self.auto_read = false;
        let last = u32::try_from(self.doc.text.len().saturating_sub(1)).unwrap_or(u32::MAX);
        let anchor = self.doc.text.floor_char_boundary(anchor.min(last) as usize) as u32;
        if self.unfold_to(anchor) {
            self.relayout();
        }
        self.view.set_anchor(anchor);
        self.view.restore(&self.doc, &self.layout, h);
    }

    /// Which entry a step through a list of places lands on.
    ///
    /// `after` is how many entries sit at or before the top of the view and
    /// `before` how many sit strictly before it; from those the step is "the
    /// first one past the top, then the rest of the count", wrapping. But
    /// the top of the view cannot say where you are once the view has
    /// stopped moving: the last screenful of a document holds several
    /// entries and scrolling to any of them leaves the same row on top, so
    /// the step landed on the first of them forever. While the view is
    /// where the last step left it, the step counts from that step instead.
    fn step_index(&self, kind: StepKind, n: i32, len: usize, after: usize, before: usize) -> usize {
        let count = usize::try_from(n.unsigned_abs()).unwrap_or(1).max(1);
        let cursor = self
            .step_cursor
            .filter(|(k, i, row)| *k == kind && *i < len && *row == self.view.scroll_row)
            .map(|(_, i, _)| i);
        if n >= 0 {
            (cursor.map_or(after, |i| i + 1) + count - 1) % len
        } else {
            // The last entry strictly before — `len - 1` when there is none,
            // which is the wrap — then back the rest.
            let last_before = cursor.unwrap_or(before) + len - 1;
            (last_before % len + len - ((count - 1) % len)) % len
        }
    }

    /// Remember this place before a jump inside the document, so `Back`
    /// returns to it. Whatever is on screen — a file, a pipe, a generated
    /// page — is named by the one function that names places; a jump in a
    /// pipe used to push an empty path, and `Back` said it could not go
    /// back to nothing.
    fn push_here(&mut self) {
        if let Some((from, anchor)) = self.location() {
            self.push_history(from, anchor);
        }
    }

    /// Forget every piece of state whose bytes or block indices belong to a
    /// parse that is about to be replaced.
    ///
    /// Both `open_path` and `reload_from` must do this, and having it written
    /// out twice is exactly how they drifted: `reload_from` learned to clear
    /// the selection ("its bytes indexed the old text") and `open_path` never
    /// did, and neither ever cleared `code_focus` — so stepping to a late
    /// code block, following a link to a shorter document and pressing `y`
    /// indexed a block that no longer existed and aborted the process.
    ///
    /// What is NOT here is anything the two disagree about on purpose:
    /// `matches` survives a reload and is re-run, `forward` is re-derived
    /// rather than dropped, and `open_path` alone clears the panes that
    /// answer questions about a file it is leaving.
    /// Close every pane that belongs to the document being left — the ONE
    /// list both ways out use (`open_path` to another document,
    /// `close_file` to the file list), so they cannot disagree again.
    ///
    /// What stays is what belongs to the app rather than the text: the
    /// settings pane and the help sheet, which have the same rows on either
    /// screen. Everything else describes, points into, or was opened on the
    /// document — a context menu's rows carry its byte offsets, a note
    /// draft is anchored in its text, the search prompt searches it.
    fn close_document_panes(&mut self) {
        self.following = false;
        self.auto_read = false;
        self.info = false;
        self.info_scroll = 0;
        self.info_links = None;
        self.forward = None;
        self.backlinks = None;
        self.mark_list = None;
        self.outline = None;
        self.peek = None;
        self.lightbox = None;
        self.menu = None;
        // NOT the draft: a note being written is never discarded, and both
        // exits refuse to leave while there is one (`LEAVE_WITH_DRAFT`).
        debug_assert!(self.notes.draft.is_none(), "left a document mid-note");
        if self.notes.draft.is_none() {
            self.notes.pane = None;
        }
        if self.searching() {
            self.mode = Mode::Normal;
        }
    }

    fn forget_derived_state(&mut self) {
        self.pending_open = None;
        self.selection = None;
        self.sel_anchor = None;
        self.selected_link = None;
        self.code_focus = None;
        // A heading click's byte, kept for the second press of a double
        // click: it names the old parse's text.
        self.click_fold = None;
        // The old parse's count; whoever shows the new one counts again.
        self.info_links = None;
        self.folded.clear();
        self.folded_details.clear();
        self.image_dims.clear();
        self.image_errors.clear();
        // NOT `image_consent`: the reader chose those files, not this parse.
        self.image_outside.clear();
        self.lightbox = None;
        self.diagram_art.clear();
        self.diagram_refused.clear();
        self.changed.clear();
        self.change_base = None;
        self.step_cursor = None;
        // A menu's rows carry the doc bytes of the parse it was opened on
        // (`Select word`, `Copy section`, `Fold`), so after a reload they
        // would select, copy or fold whatever text now sits at those bytes.
        self.menu = None;
    }

    /// Re-read the open file in place: same document identity, new content.
    ///
    /// What survives, and why it can: the anchor is a doc byte, so an append
    /// — the agent-writing-a-log case — moves nothing at all. A rewrite
    /// follows an unchanged paragraph by content and otherwise resolves its
    /// old source place within the new text. Search re-runs its kept pattern;
    /// history and the stashed home screen are untouched. The
    /// selection clears — its bytes indexed the old text. On error (a
    /// vanished file) the last good parse stays on screen; the caller notes.
    pub fn reload(&mut self) -> std::io::Result<()> {
        let Some(path) = self.file.clone() else {
            return Ok(());
        };
        let src = read_document(&path)?;
        // Against the document as the reader last acknowledged it, not as
        // it was one write ago: an agent that saves three times in a row
        // has made one set of changes, and the third save must not wipe
        // the marks the first two left.
        let base = self
            .change_base
            .take()
            .unwrap_or_else(|| block_census(&self.doc));
        self.reload_from(&src);
        self.mark_changes(base.clone());
        self.change_base = Some(base);
        self.note = Some(match self.changed.len() {
            // Everything differs: a rewrite, and a mark on every block would
            // say nothing a reader cannot see. Or nothing a reader can see
            // differs at all.
            0 => "reloaded".into(),
            1 => "reloaded — 1 change · c goes to it".into(),
            n => format!("reloaded — {n} changes · c goes to the next"),
        });
        Ok(())
    }

    /// Which blocks of the document are not in `before`: the ones the
    /// reload changed or added.
    ///
    /// By content, not position — inserting a paragraph at the top moves
    /// every block after it and changes none of them. A block is unchanged
    /// if the old document had one with the same text that has not already
    /// been matched, so a repeated line is counted as many times as it
    /// appears. What was deleted leaves no block to mark, and is not shown.
    fn mark_changes(&mut self, mut before: HashMap<u64, u32>) {
        self.changed.clear();
        if before.is_empty() {
            return; // there was nothing to have changed from
        }
        let mut changed = Vec::new();
        for i in 0..self.doc.block_count() {
            let b = BlockIdx(i as u32);
            match before.get_mut(&block_hash(&self.doc, b)) {
                Some(n) if *n > 0 => *n -= 1,
                _ => changed.push(b),
            }
        }
        // A rewrite marks nothing; see the note in `reload`.
        if changed.len() < self.doc.block_count() {
            self.changed = changed;
        }
    }

    fn parse_adapting(&self, src: &str) -> Document {
        adapt(src, self.diff_ok)
    }

    /// The body of [`Self::reload`], for a document that has no file to
    /// re-read — a piped stream re-parses through here on every append.
    /// Sets no note: one reload is an event, a stream of them is weather.
    pub fn reload_from(&mut self, src: &str) {
        // A new parse has new byte positions and node IDs. Carry the
        // reading context by content/name, as saved positions already do.
        // This is shared by file reloads and arriving chunks of a pipe.
        // A place the last reload could not find is held (`reload_hold`)
        // for as long as the reader has not moved since: `cmd > PLAN.md`
        // empties the file, then writes it, and the reload in between
        // finds no paragraph to keep — chaining from that would lose the
        // place for good. Moving, or setting a mark, lets go of it. The
        // held place is only ever tried FIRST, never instead: once it is
        // gone for good (the paragraph was rewritten, not just briefly
        // missing), the place this document gives is the one that follows
        // the text, and the hold is let go of.
        let hold = self
            .reload_hold
            .take()
            .filter(|h| h.anchor == self.view.anchor && h.marks == self.marks);
        let fresh = crate::state::Place::kept(&self.doc, DocByte(self.view.anchor));
        let search_place = match self.mode {
            Mode::Search { saved, .. } => {
                Some(crate::state::Place::kept(&self.doc, DocByte(saved)))
            }
            Mode::Normal => None,
        };
        let current_place = self.matches.as_ref().and_then(|matches| {
            matches
                .current
                .and_then(|i| matches.ranges.get(i))
                .map(|range| crate::state::Place::kept(&self.doc, DocByte(range.start)))
        });
        let folds = self.fold_keys();
        let (elsewhere, stand_ins) = self.marks_from_elsewhere();
        let fresh_marks = self.mark_carriers(&stand_ins);
        let drag = self.drag_carrier();
        let had_no_blocks = self.doc.block_count() == 0;
        self.table_offsets.clear();
        self.doc = self.parse_adapting(src);
        crate::annotation_state::reanchor(self);
        self.forget_derived_state();
        self.rebuild_math_art();
        self.words = word_count(&self.doc.text);
        self.has_headings = self
            .doc
            .nodes
            .iter()
            .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. }));
        // Resolve before laying out: unchanged paragraphs follow edits
        // above them; removed text falls back to a valid source position.
        let held_places = hold.as_ref().map(|h| h.places.clone()).unwrap_or_default();
        // Oldest first: the place before the first missing read is the
        // reader's own; a later one is where the source place landed.
        let place = held_places
            .iter()
            .copied()
            .find(|p| kept_found(*p, &self.doc))
            .unwrap_or(fresh);
        self.view.set_anchor(place.resolve(&self.doc).0);
        if let (Mode::Search { saved, .. }, Some(place)) = (&mut self.mode, search_place) {
            *saved = place.resolve(&self.doc).0;
        }
        // A paragraph edited where it stood is still the reader's: holding
        // its old text let that text, reappearing anywhere later, pull a
        // reader who never moved away from the edit.
        let place_found = kept_found(place, &self.doc) || place.edited_in_place(&self.doc);
        let held_marks = hold.and_then(|h| h.carriers);
        let marks_found =
            self.marks_after_reload(held_marks.as_deref(), &fresh_marks, had_no_blocks);
        self.add_marks_at(&elsewhere);
        // Carrying can merge marks (two whose blocks became one) or drop
        // them all, and the open list's selection indexes the old ones.
        self.mark_list = self
            .mark_list
            .filter(|_| !self.marks.is_empty())
            .map(|i| i.min(self.marks.len() - 1));
        self.apply_fold_keys(&folds);
        self.lay_out_new_document();
        self.pull_out_of_folds();
        self.carry_drag(drag);
        // Hold what is still missing: the oldest place that had it, so a
        // run of short writes cannot walk it away a step at a time.
        let places = if place_found {
            Vec::new()
        } else {
            hold_places(held_places, fresh)
        };
        self.arm_hold(
            places,
            (!marks_found).then(|| held_marks.unwrap_or(fresh_marks)),
        );
        if let Some(old) = self.matches.take() {
            let mut m = search(&self.doc, &old.pattern, old.flexible_ws);
            m.current = current_place.and_then(|place| {
                let byte = place.resolve(&self.doc).0;
                m.ranges
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, range)| range.start.abs_diff(byte))
                    .map(|(i, _)| i)
            });
            self.matches = Some(m);
        }
        if let Some(o) = self.outline.as_mut() {
            o.selected = 0; // re-clamped against the new headings on use
        }
        self.resolve_wikilinks();
        self.find_dead_links();
        // After the wikilinks, not before: they are kept by link id, and
        // the ids are this parse's now.
        if self.forward.is_some() {
            // The rows indexed the old parse; re-derive rather than lie.
            let rows = forward_rows(self);
            if let Some(f) = self.forward.as_mut() {
                f.rows = rows;
                f.selected = f.selected.min(f.rows.len().saturating_sub(1));
            }
        }
        self.count_info_links();
        if self.following {
            self.view
                .scroll_to(&self.doc, &self.layout, u32::MAX, self.text_h());
        }
    }

    /// The directory links resolve against: the document's own, the searched
    /// root for a results document, or the working directory for a pathless
    /// (piped) document — `git show | carrel` run inside a repo makes its
    /// relative links work.
    fn doc_dir(&self) -> PathBuf {
        self.file
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| self.results_root.clone())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// The blocks a fold hides: everything strictly inside a folded
    /// heading's span, nested headings included, and the body of every
    /// folded `<details>` — its summary stays visible, like a folded
    /// heading's own line does. Derived per call from `folded` × the
    /// section index × `doc.details` — never stored.
    fn hidden_blocks(&self) -> std::collections::HashSet<BlockIdx> {
        if self.folded.is_empty() && self.folded_details.is_empty() {
            return std::collections::HashSet::new();
        }
        // Every section end in one pass, and the spans merged, so the cost
        // is the blocks plus the folds: `zM` over a `git log` folds a
        // heading per commit, and asking each fold for its end and each
        // block about each fold took seconds, again on every resize.
        let mut spans: Vec<(u32, u32)> = self
            .doc
            .section_ends()
            .into_iter()
            .filter(|(id, _)| self.folded.contains(id))
            .map(|(id, end)| (self.doc.nodes[id.0 as usize].doc.end, end))
            .collect();
        spans.extend(self.folded_details.iter().filter_map(|&i| {
            self.doc
                .details
                .get(i as usize)
                .map(|r| (r.summary.end, r.end))
        }));
        let spans = merge_open_spans(spans);
        (0..self.doc.block_count())
            .map(|i| BlockIdx(i as u32))
            .filter(|&b| {
                let start = self.doc.node_for_block(b).doc.start;
                // The last span opening before `start` is the only one that
                // can hold it: the merged spans are disjoint and in order.
                let i = spans.partition_point(|&(from, _)| from < start);
                i > 0 && start < spans[i - 1].1
            })
            .collect()
    }

    /// Unfold every folded section that hides `byte`. Returns whether
    /// anything changed. A byte inside a folded heading's own text is
    /// visible already, so the heading itself does not count; the same
    /// holds for a `<details>` summary row.
    fn unfold_to(&mut self, byte: u32) -> bool {
        let mut changed = false;
        for id in self.doc.section_path(byte) {
            if byte > self.doc.nodes[id.0 as usize].doc.end && self.folded.remove(&id) {
                changed = true;
            }
        }
        // A details body hides its byte only when the byte sits strictly
        // inside it; a byte at or past `end` belongs to later content.
        let victims: Vec<u32> = self
            .folded_details
            .iter()
            .copied()
            .filter(|&i| {
                self.doc
                    .details
                    .get(i as usize)
                    .is_some_and(|r| byte > r.summary.end && byte < r.end)
            })
            .collect();
        for i in victims {
            self.folded_details.remove(&i);
            changed = true;
        }
        changed
    }

    /// The next code block in direction `n`, from wherever the cursor is.
    ///
    /// `n == 0` means "the one at or after the current position", which is
    /// what `y` uses when nothing is focused yet. Stepping is over code
    /// blocks alone, not every block — `{`/`}` already walk all of them, and
    /// a motion that stops at every paragraph is useless for the thing this
    /// exists to serve: getting the command out of an agent's answer.
    #[must_use]
    pub fn next_code_block(&self, n: i32) -> Option<BlockIdx> {
        let is_code = |b: u32| {
            matches!(
                self.doc.node_for_block(BlockIdx(b)).kind,
                carrel_core::NodeKind::CodeBlock { .. }
            )
        };
        let last = u32::try_from(self.doc.block_count()).ok()?.checked_sub(1)?;
        let here = self
            .code_focus
            .map_or_else(|| self.layout.block_at_row(self.view.scroll_row).0, |b| b.0);
        if n == 0 {
            return (here..=last).find(|&b| is_code(b)).map(BlockIdx);
        }
        let mut at = here;
        for _ in 0..n.unsigned_abs() {
            let found = if n < 0 {
                (0..at).rev().find(|&b| is_code(b))
            } else {
                (at.saturating_add(1)..=last).find(|&b| is_code(b))
            };
            at = found?;
        }
        Some(BlockIdx(at))
    }

    /// The one gate every byte-targeted jump goes through: **anything that
    /// reveals a byte unfolds its way there** — search, outline, links,
    /// fragments, back. A fold must never make a destination unreachable.
    pub fn reveal_byte(&mut self, byte: u32, h: u16, at: crate::action::Where) {
        if self.unfold_to(byte) {
            self.relayout();
        }
        self.reveal_table_byte(byte);
        self.view.reveal(&self.doc, &self.layout, byte, h, at);
    }

    /// Reveal horizontally without disturbing the vertical reading anchor.
    fn reveal_table_byte(&mut self, byte: u32) {
        let b = self.doc.block_at_doc(DocByte(byte));
        if self.wrap_tables && self.table_max_offset(b) > 0 {
            let mut rows = Vec::new();
            self.layout.rows_for(&self.doc, b, &mut rows);
            if let Some(row) = rows.iter().find(|r| r.doc.contains(&byte)) {
                let prefix = &self.doc.text[row.doc.start as usize..byte as usize];
                let col = crate::layout::table_columns(prefix);
                let width = u32::from(self.block_span_x(b).1.saturating_sub(row.indent).max(1));
                let offset = self.table_offset(b);
                if col < offset || col >= offset.saturating_add(width.saturating_sub(1)) {
                    self.table_offsets.insert(b, col.saturating_sub(width / 2));
                }
            }
        }
    }

    /// Re-derive the page after `folded` changed: if the anchor's block is
    /// now hidden, the reader is "at" the folded heading — pull the anchor
    /// to it before restoring, or restore would land on an arbitrary
    /// neighbour of a row that no longer exists.
    fn after_fold_change(&mut self) {
        self.relayout();
        self.pull_out_of_folds();
    }

    /// If the anchor's row is hidden by a fold, put it on the outermost
    /// folded heading over it and restore the view there. Asked after a fold
    /// changes and after a reload — a reload that deletes the heading the
    /// reader sat on hands their place to text under the fold above.
    fn pull_out_of_folds(&mut self) {
        let mut b = crate::view::anchor_block(&self.doc, self.view.anchor);
        // A gap row's anchor is the separator AFTER its block, which
        // `anchor_block` gives to the block below; the row belongs to the
        // block above, and that is the one whose folding hides it.
        if b.get() > 0 && self.view.anchor < self.doc.node_for_block(b).doc.start {
            b = BlockIdx(b.get() as u32 - 1);
        }
        if self.layout.height(b) == 0 {
            let anchor = self.view.anchor;
            if let Some(&id) = self
                .doc
                .section_path(anchor)
                .iter()
                // The OUTERMOST folded heading: an inner one inside it is
                // hidden too, so `zM` from a subsection pulled the anchor
                // to a heading that was itself off the page, and the reader
                // came back in the next section.
                .find(|id| self.folded.contains(id))
            {
                self.view
                    .set_anchor(self.doc.nodes[id.0 as usize].doc.start);
            }
            let h = self.text_h();
            self.view.restore(&self.doc, &self.layout, h);
        }
    }

    /// `za`'s target: the innermost section for the top-visible byte — the
    /// breadcrumb's own byte, except a heading at the top of the view
    /// targets itself (the breadcrumb pops it; a fold should grab it).
    ///
    /// A `<details>` region competes by the same rule sections do: whichever
    /// candidate *starts deeper* wins, and a summary at the top of the view
    /// targets its own region outright, exactly as a heading does.
    fn fold_target(&self) -> Option<FoldTarget> {
        let b = self.layout.block_at_row(self.view.scroll_row);
        if b.get() >= self.doc.block_count() {
            return None;
        }
        let node = self.doc.node_for_block(b);
        if matches!(node.kind, carrel_core::NodeKind::Heading { .. }) {
            return Some(FoldTarget::Section(node.id));
        }
        // The top block carries a summary: that region is the target.
        if let Some((i, _)) = self
            .doc
            .details
            .iter()
            .enumerate()
            .find(|(_, r)| node.doc.contains(&r.summary.start))
        {
            return Some(FoldTarget::Details(u32::try_from(i).unwrap_or(u32::MAX)));
        }
        let byte = node.doc.start;
        let sec = self.doc.section_path(byte).last().copied();
        let det = self
            .doc
            .details
            .iter()
            .position(|r| r.summary.end < byte && byte < r.end);
        match (det, sec) {
            (Some(i), Some(h)) => {
                let detail_first =
                    self.doc.details[i].summary.start > self.doc.nodes[h.0 as usize].doc.start;
                Some(if detail_first {
                    FoldTarget::Details(u32::try_from(i).unwrap_or(u32::MAX))
                } else {
                    FoldTarget::Section(h)
                })
            }
            (Some(i), None) => Some(FoldTarget::Details(u32::try_from(i).unwrap_or(u32::MAX))),
            (None, Some(h)) => Some(FoldTarget::Section(h)),
            (None, None) => None,
        }
    }

    /// Resume the saved reading position for the open file, silently, with a
    /// note. Called by `open_path` — and by the binary for a direct
    /// `carrel FILE` open, which builds its `App` without `open_path`.
    pub fn restore_position(&mut self) {
        // The bookmarks are this file's too. Loaded here, where `file` is
        // already the document being opened, and nowhere earlier: until
        // 2026.10.21 `open_path` loaded them before it set `file`, so every
        // opener read the PREVIOUS document's bookmarks — none come back
        // when a file is reopened, and the first `m` in the next file saved
        // the last one's marks under its name.
        self.load_marks();
        // Collapsed sections first: the saved position is a row of the
        // document as it was left, and that document had them collapsed.
        if let (Some(dir), Some(file)) = (self.state_dir.as_deref(), self.file.as_deref()) {
            let keys = crate::state::load_folds_in(dir, file);
            if self.apply_fold_keys(&keys) {
                self.relayout();
            }
        }
        if let (Some(dir), Some(file)) = (self.state_dir.as_deref(), self.file.as_deref())
            && let Some(saved) = crate::state::load_position_in(dir, file)
            && let DocByte(at) = saved.resolve(&self.doc)
            && at > 0
        {
            self.view.set_anchor(at);
            self.view.restore(&self.doc, &self.layout, self.text_h());
            self.note = Some("resumed where you left off · Home for the top".into());
        }
    }

    /// Resolve this document's links against the folder it is in.
    ///
    /// Every opener does this itself. This is for the ONE document that does
    /// not come through an opener: the file named on the command line, which
    /// the binary builds by hand and only then tells where it lives. Without
    /// it a `[[note]]` in that document answered "no document named 'note'"
    /// with the note sitting beside it — wikilinks worked from the file list
    /// and not from `carrel notes.md`.
    pub fn index_links(&mut self) {
        self.resolve_wikilinks();
        self.find_dead_links();
    }

    /// Count the info card's local links for the document now showing, if
    /// the card is up. After the wikilinks are resolved, never before.
    fn count_info_links(&mut self) {
        self.info_links = self.info.then(|| LinkCounts::of(self));
    }

    /// Resolve every `[[wikilink]]` target once per document. One directory
    /// listing and one fold of the index for all of them
    /// ([`crate::wiki::Resolver`]) — cheap, and it gives the painter a
    /// synchronous answer for `file://` hyperlinks.
    fn resolve_wikilinks(&mut self) {
        self.wiki.clear();
        let dir = self.doc_dir();
        let dir = dir.as_path();
        let index = self
            .home_stash
            .as_deref()
            .map_or(&[][..], |h| h.entries.as_slice());
        // The folder rule: a note outside the library is not looked for.
        let root = self.library_root().map(Path::to_path_buf);
        let mut pass = crate::wiki::Resolver::new(dir, index).within(root.as_deref());
        for i in 0..self.doc.links.len() {
            let id = LinkId(u32::try_from(i).unwrap_or(u32::MAX));
            if !self.doc.is_wikilink(id) {
                continue;
            }
            let target = &self.doc.links[i];
            let bare = target.split('#').next().unwrap_or("");
            if bare.is_empty() {
                continue; // [[#Heading]] — in-document, nothing to resolve
            }
            if let Some(p) = pass.resolve(bare) {
                self.wiki.insert(id, p);
            }
        }
    }

    /// Where a wikilink's name leads when that is OUTSIDE the folder this
    /// session reads within, found without touching the disk: the path a
    /// follow asks about before opening. `None` for a name that stays
    /// inside, whose file the resolver has already looked for.
    fn wiki_outside(&self, bare: &str) -> Option<PathBuf> {
        let dir = self.doc_dir();
        let bounds = crate::wiki::Bounds::new(&dir, self.library_root());
        let name = Path::new(bare);
        if bounds.admit(name).is_some() {
            return None;
        }
        let here = Some(dir)
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from("."));
        let here = here.canonicalize().unwrap_or(here);
        let mut target = crate::wiki::fold_lexically(&here.join(name));
        if target.extension().is_none() {
            target.as_mut_os_string().push(".md");
        }
        Some(target)
    }

    /// Which links lead nowhere, so the painter can say so before a click
    /// does. Asked once per document, like the wikilinks above — never per
    /// frame, because the answer is a `stat`.
    ///
    /// Only what carrel could open is judged: a relative path inside the
    /// folder, a `#fragment` in this document, a `[[note]]`. A URL is never
    /// checked (carrel fetches nothing), and neither is a path that leaves
    /// the folder — a document is untrusted, and probing wherever it points
    /// is a thing a reader should not do on its behalf. A pipe that is still
    /// arriving is not judged either: its links change with every chunk.
    fn find_dead_links(&mut self) {
        /// Links judged per document. Past this the rest are left unmarked:
        /// unknown, not dead.
        const MAX: usize = 2000;
        self.dead_links.clear();
        self.link_files.clear();
        // No links, nothing to judge — and the slug and title sets below
        // cost a walk over every heading. `yes '# x' | carrel` has millions
        // and not one link, and building them took seconds per reparse.
        if self.is_live_pipe() || self.doc.links.is_empty() {
            return;
        }
        // Asked once, not once per link: a table of contents is hundreds of
        // fragments, and each of these walks every heading.
        let slugs: std::collections::HashSet<String> = self
            .doc
            .heading_slugs()
            .into_iter()
            .map(|(_, slug)| slug)
            .collect();
        let named =
            |f: &str| slugs.contains(f) || self.doc.anchors.iter().any(|(name, _)| &**name == f);
        let fragment_lives =
            |f: &str| named(f) || crate::links::percent_decoded(f).is_some_and(|d| named(&d));
        let titles: std::collections::HashSet<String> = self
            .headings()
            .iter()
            .map(|b| self.doc.block_text(*b).trim().to_ascii_lowercase())
            .collect();
        // A file named bare (`carrel notes.md`) has the empty path for a
        // folder, which resolves to nothing: every target then looked
        // outside the folder and none was judged.
        let dir = Some(self.doc_dir())
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from("."));
        let dir = dir
            .canonicalize()
            .or_else(|_| std::path::absolute(&dir))
            .unwrap_or(dir);
        let root = self.library_root().and_then(|r| r.canonicalize().ok());
        let mut dead = std::collections::HashSet::new();
        let mut files = HashMap::new();
        for i in 0..self.doc.links.len().min(MAX) {
            let id = LinkId(u32::try_from(i).unwrap_or(u32::MAX));
            let dest = self.doc.links[i].as_ref();
            let (bare, frag) = match dest.split_once('#') {
                Some((b, f)) => (b, Some(f)),
                None => (dest, None),
            };
            let is_dead = if self.doc.is_wikilink(id) {
                if bare.is_empty() {
                    // `[[#Heading]]` carries heading text or a slug.
                    frag.is_some_and(|f| {
                        !fragment_lives(f) && !titles.contains(&f.trim().to_ascii_lowercase())
                    })
                } else {
                    // One that leaves the folder was not looked for, so
                    // nothing is known of it: not dead, like a markdown
                    // link that leaves.
                    !self.wiki.contains_key(&id) && self.wiki_outside(bare).is_none()
                }
            } else if has_scheme(dest) {
                false
            } else if bare.is_empty() {
                frag.is_some_and(|f| {
                    !f.is_empty() && line_fragment(f).is_none() && !fragment_lives(f)
                })
            } else {
                // Every name the link might mean, folded WITHOUT touching the
                // disk. If any of them leaves the folder the link is not
                // looked at — not judged, and not probed either: a document
                // is untrusted, and a `stat` of wherever it points (a network
                // mount, another user's files) is a thing it should not be
                // able to make a reader do by being opened.
                match local_link(&dir, root.as_deref(), bare) {
                    LocalLink::Outside => false,
                    LocalLink::Missing => true,
                    LocalLink::File(path) => {
                        files.insert(id, path);
                        false
                    }
                }
            };
            if is_dead {
                dead.insert(id);
            }
        }
        self.dead_links = dead;
        self.link_files = files;
    }

    /// Every heading, in reading order, as layout blocks. Derived, never
    /// stored — a heading list cannot go stale because it never exists
    /// between frames.
    #[must_use]
    pub fn headings(&self) -> Vec<BlockIdx> {
        (0..self.doc.block_count())
            .map(|i| BlockIdx(u32::try_from(i).unwrap_or(u32::MAX)))
            .filter(|b| {
                matches!(
                    self.doc.node_for_block(*b).kind,
                    carrel_core::NodeKind::Heading { .. }
                )
            })
            .collect()
    }

    /// The document-info card's rows: `(label, value)`, derived fresh every
    /// call from the parse and the counters already kept — all but the
    /// local link count, which asks the disk and so is taken when the card
    /// opens ([`Self::info_links`]).
    #[must_use]
    pub fn info_rows(&self) -> Vec<(&'static str, String)> {
        let mut headings = 0usize;
        let mut code = 0usize;
        let mut tables = 0usize;
        let mut images = 0usize;
        let mut math = 0usize;
        for n in &self.doc.nodes {
            match n.kind {
                carrel_core::NodeKind::Heading { .. } => headings += 1,
                carrel_core::NodeKind::CodeBlock { .. } => code += 1,
                carrel_core::NodeKind::Table { .. } => tables += 1,
                carrel_core::NodeKind::Image { .. } => images += 1,
                carrel_core::NodeKind::Math => math += 1,
                _ => {}
            }
        }
        // The links pane's own rows, counted — so the two can never
        // disagree about what a link is, or how many there are.
        let links = self.info_links.unwrap_or_else(|| LinkCounts::of(self));
        let mut rows = vec![
            (
                "document",
                if self.path.is_empty() {
                    "(stdin)".into()
                } else {
                    self.path.clone()
                },
            ),
            ("words", self.words.to_string()),
            (
                "reading time",
                format!("{} min total", self.words.div_ceil(READING_WPM)),
            ),
            ("headings", headings.to_string()),
            ("code blocks", code.to_string()),
            ("tables", tables.to_string()),
            (
                "images",
                match (images, self.image_kind) {
                    (0, _) => "0".to_string(),
                    (n, Some(kind)) => format!("{n} · shown as {kind}"),
                    (n, None) => n.to_string(),
                },
            ),
            ("math blocks", math.to_string()),
            ("links", links.to_string()),
            (
                "footnotes",
                format!(
                    "{} refs · {} notes",
                    self.doc.footnote_refs().len(),
                    self.doc.footnote_defs().len()
                ),
            ),
            ("tasks", {
                let ts = self.doc.tasks();
                let done = ts.iter().filter(|t| t.done).count();
                format!("{done} of {} done", ts.len())
            }),
            ("details folds", self.doc.details.len().to_string()),
            ("bookmarks", self.marks.len().to_string()),
        ];
        if let Some(t) = self.mtime {
            // Human date, no chrono: the state file's own epoch-seconds habit,
            // formatted as Y-M-D by hand.
            let secs = t
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| u64::min(d.as_secs(), 253_402_300_799));
            rows.push(("last changed", format_epoch(secs)));
        }
        rows
    }

    /// Headings surviving the outline filter, best match first. The same
    /// fuzzy rule the home screen's `refilter` uses, so the two pickers
    /// feel like one; an empty filter is every heading in reading order.
    #[must_use]
    pub fn outline_matches(&self) -> Vec<BlockIdx> {
        let needle = self
            .outline
            .as_ref()
            .map(|o| o.filter.trim().to_lowercase())
            .unwrap_or_default();
        if needle.is_empty() {
            return self.headings();
        }
        let mut scored: Vec<(i32, BlockIdx)> = self
            .headings()
            .into_iter()
            .filter_map(|b| {
                let n = self.doc.node_for_block(b);
                crate::fuzzy::score(
                    &self.doc.text[n.doc.start as usize..n.doc.end as usize],
                    &needle,
                )
                .map(|s| (s, b))
            })
            .collect();
        scored.sort_by_key(|&(rank, _)| std::cmp::Reverse(rank));
        scored.into_iter().map(|(_, b)| b).collect()
    }

    /// The margin outline's rows: every heading, with its level, and whether
    /// it encloses where the reader is.
    ///
    /// Derived per call from the section index, never stored — the same rule
    /// the breadcrumb and folding follow, and the reason a fold or a reload
    /// cannot leave it stale.
    #[must_use]
    pub fn margin_rows(&self) -> Vec<(BlockIdx, u8, bool)> {
        let here = self.doc.section_path(self.view.anchor);
        self.headings()
            .into_iter()
            .map(|b| {
                let n = self.doc.node_for_block(b);
                let level = match n.kind {
                    carrel_core::NodeKind::Heading { level } => level,
                    _ => 1,
                };
                (b, level, here.contains(&n.id))
            })
            .collect()
    }

    /// Which margin-outline row a click at `row` lands on.
    ///
    /// **The inverse of the paint**, and it takes its window from the same
    /// place: `text_y` for the top edge, `text_h` for the height. A hit-test
    /// that re-derived either would drift, and no frame test would see it.
    #[must_use]
    pub fn margin_row_at(&self, col: u16, row: u16) -> Option<BlockIdx> {
        let g = self.gutter_w();
        if g == 0 || col < PAD_LEFT || col >= PAD_LEFT + g {
            return None;
        }
        let top = self.text_y();
        // Bounded at BOTH ends. `row < top` alone left the gutter's columns
        // live all the way down the terminal, so a click on the status row
        // resolved to whatever heading `first + i` happened to reach and
        // jumped there. Invisible with a handful of headings, because the
        // index ran off the end and returned `None` by accident; a real hit
        // on a real heading once the outline is longer than the text is tall.
        if row < top || row >= top + self.text_h() {
            return None;
        }
        let rows = self.margin_rows();
        let i = usize::from(row - top);
        // The painted window starts at the same offset the painter uses.
        let first = margin_first(&rows, usize::from(self.text_h()));
        rows.get(first + i).map(|(b, _, _)| *b)
    }

    /// Point the reader's cursors at `byte`, the way Neovim's
    /// `mousemodel=popup_setpos` moves the text cursor before opening a
    /// context menu.
    ///
    /// A reader has no text cursor, but it has two things a menu item acts
    /// through — the selected link and the code-block cursor — and a menu
    /// that offered `Copy code block` while the cursor sat on a different
    /// block would copy the wrong one. Doing it here, at open time, also
    /// means the status bar names the link the menu is about before the
    /// first row is read.
    pub fn aim_at(&mut self, byte: u32) {
        let block = self.doc.block_at_doc(carrel_core::DocByte(byte));
        let node = self.doc.node_for_block(block);
        if matches!(node.kind, NodeKind::CodeBlock { .. }) {
            self.code_focus = Some(block);
        }
        if let Some(id) = node
            .inlines
            .iter()
            .find(|i| i.link.is_some() && i.doc.contains(&byte))
            .and_then(|i| i.link)
        {
            self.selected_link = Some(id);
        }
    }

    /// Doc position of a link's first visible run, for revealing it.
    fn link_pos(&self, id: LinkId) -> Option<u32> {
        self.doc
            .nodes
            .iter()
            .flat_map(|n| n.inlines.iter())
            .find(|i| i.link == Some(id))
            .map(|i| i.doc.start)
    }

    /// The prose budget — what a paragraph wraps at.
    #[must_use]
    pub fn text_w(&self) -> u16 {
        Self::text_size(
            self.cols,
            self.rows,
            self.hints,
            self.band(),
            self.max_width,
            self.gutter_w(),
        )
        .0
        .max(1)
    }

    /// The bleed budget — what a table, code block, image or math block may
    /// use. Equal to [`Self::text_w`] whenever the measure is not binding.
    #[must_use]
    pub fn bleed_w(&self) -> u16 {
        Self::text_size(
            self.cols,
            self.rows,
            self.hints,
            self.band(),
            self.max_width,
            self.gutter_w(),
        )
        .1
        .max(1)
    }

    #[must_use]
    pub fn text_h(&self) -> u16 {
        Self::text_size(
            self.cols,
            self.rows,
            self.hints,
            self.band(),
            self.max_width,
            self.gutter_w(),
        )
        .2
        .max(1)
    }

    /// Estimated minutes of reading left, or `None` when saying so is noise.
    ///
    /// Derived from the same scroll fraction the percentage uses, so the two
    /// can never disagree about how far in you are. Suppressed below a minute
    /// and at the end of the document: "0 min left" tells a reader nothing,
    /// and a reading desk should be quiet when it has nothing to add.
    #[must_use]
    pub fn minutes_left(&self) -> Option<usize> {
        let max = self.layout.max_scroll(self.text_h());
        if max == 0 || self.words == 0 {
            return None;
        }
        let read = f64::from(self.view.scroll_row.min(max)) / f64::from(max);
        #[allow(clippy::cast_precision_loss, clippy::cast_sign_loss)]
        let left = ((self.words as f64) * (1.0 - read) / (READING_WPM as f64)).round() as usize;
        (left >= 1).then_some(left)
    }

    /// The prose column's left edge for this app's geometry.
    #[must_use]
    pub fn text_x_now(&self) -> u16 {
        Self::text_x(self.cols, self.max_width, self.gutter_w())
    }

    /// A block's horizontal extent: where it paints, and how wide.
    ///
    /// **The single source for both directions.** `render.rs` builds its Rect
    /// from this and [`Self::doc_span_at`] bounds a click by it. They used to
    /// compute it separately, and agreed only for prose: `block_area` painted
    /// tables, code, math and images against the BLEED column and re-centred a
    /// wide table, while the hit-test bounded every click by the PROSE column.
    /// Whenever bleed exceeded the measure — that is, at 95 columns or wider
    /// with the default 90-column measure, so any maximized terminal — a click
    /// on a wide table resolved thirteen columns to the left of what was
    /// painted, and clicks on its outer thirds were rejected outright.
    /// Selection, double-click-word, triple-click-block and link-follow were
    /// all wrong together.
    ///
    /// Returns columns in screen space, already clamped to the text area.
    #[must_use]
    pub fn block_span_x(&self, block: BlockIdx) -> (u16, u16) {
        // The bleed area starts past the margin outline: `bleed_w` already
        // gives the gutter's columns up, so measuring from the side pad
        // alone centred a wide table across the outline's rows.
        let full_x = Self::side_pad(self.cols) + self.gutter_w();
        let full_w = self.bleed_w();
        let full_right = full_x.saturating_add(full_w);
        let prose_x = self.text_x_now();
        let node = self.doc.node_for_block(block);
        // The width the layout WRAPPED this block at. Everything but a table
        // paints at exactly that width from the prose column's left edge:
        // `layout::block_width` already subtracted the inset, so the rect and
        // the rows it holds are one number, not two that happen to agree.
        let budget = self.layout.block_width(&node.kind);
        let carrel_core::NodeKind::Table { cols, .. } = &node.kind else {
            let x = prose_x.min(full_right.saturating_sub(1));
            return (x, budget.min(full_right - x));
        };
        if budget <= self.text_w() || cols.is_empty() {
            // Bound to the measure: the fixed column — and to the text
            // area's right edge. A table with no columns (display math
            // written straight under a table's last row makes one) has the
            // whole bleed for a budget, and from the prose column that ran
            // off a wide window, where focus mode indexed the frame.
            let x = prose_x.min(full_right.saturating_sub(1));
            return (x, budget.min(full_right - x));
        }
        // Centre a wide table by the width it actually occupies.
        let aligned = cols.iter().map(|&c| u32::from(c)).sum::<u32>()
            + 3 * (cols.len() as u32 - 1)
            + u32::from(node.indent);
        let aligned = u16::try_from(aligned).unwrap_or(u16::MAX).min(full_w);
        let x = if aligned > self.text_w() {
            full_x + (full_w - aligned) / 2
        } else {
            prose_x
        };
        // Never run off the right edge, and never start left of the text area.
        let x = x.max(full_x).min(full_right.saturating_sub(1));
        (x, full_right - x)
    }

    /// The `(start, end)` doc bytes of the grapheme cluster under a pointer
    /// cell, or `None` outside the text area / off the end of the content.
    ///
    /// **The one place a screen position becomes a byte** — everything
    /// downstream is doc space, which is what lets a selection survive a
    /// resize. It hit-tests against [`Self::block_span_x`], the same function
    /// `render.rs` paints from; if the two ever diverge, every click lands on
    /// the wrong byte and no frame test narrower than the measure can see it.
    #[must_use]
    pub fn doc_span_at(&self, col: u16, row: u16) -> Option<(u32, u32)> {
        let top = self.text_y();
        if row < top || row >= top + self.text_h() {
            return None;
        }
        let vrow = self.view.scroll_row + u32::from(row - top);
        let block = self.layout.block_at_row(vrow);
        if block.get() >= self.doc.block_count() {
            return None;
        }
        // The BLOCK's column, not the prose column: a wide table paints
        // outside the measure, and a click on it must resolve against the
        // geometry it was actually painted with. See `block_span_x`.
        let (block_x, block_w) = self.block_span_x(block);
        if col < block_x || col >= block_x.saturating_add(block_w) {
            return None;
        }
        let mut rows = Vec::new();
        let sub = vrow.saturating_sub(self.layout.row_start(block));
        let base = self.layout.rows_window(&self.doc, block, sub, 1, &mut rows);
        let r = self.visible_row(rows.get(usize::try_from(sub - base).ok()?)?);
        if r.doc.is_empty() || col - block_x < r.indent {
            return None;
        }
        let text = self
            .doc
            .text
            .get(r.doc.start as usize..r.doc.end as usize)?;
        Some(carrel_core::cluster_at_col(
            text,
            r.doc.start,
            r.indent,
            col - block_x,
        ))
    }

    /// Where a drag that has wandered off the text lands: the nearest caret
    /// position, as an empty `(byte, byte)` span, so the selection's
    /// `min`/`max` arithmetic takes exactly the text up to it and no more.
    ///
    /// [`Self::doc_span_at`] answers `None` anywhere that is not a character,
    /// and a drag fed only through it dropped every motion off the text — so
    /// a drag released on the blank row under a paragraph, in the margin, or
    /// on the status row copied nothing at all. Every terminal and every GUI
    /// clamps instead: right of a row is that row's end, left of it is its
    /// start, a blank gap row is the end of the block above, and above or
    /// below the text area is the first visible row's start or the last
    /// one's end. `None` only when there is no text to land on.
    #[must_use]
    pub fn doc_drag_at(&self, col: u16, row: u16) -> Option<(u32, u32)> {
        enum Side {
            Start,
            End,
            Col,
        }
        if let Some(span) = self.doc_span_at(col, row) {
            return Some(span);
        }
        let top = self.text_y();
        let h = self.text_h();
        if h == 0 || self.doc.block_count() == 0 {
            return None;
        }
        let (row, side) = if row < top {
            (top, Side::Start)
        } else if row >= top + h {
            (top + h - 1, Side::End)
        } else {
            (row, Side::Col)
        };
        let vrow = self.view.scroll_row + u32::from(row - top);
        let caret = |b: u32| Some((b, b));
        // Below the last row of the document — a short document leaves the
        // bottom of the text area empty — is the end of everything.
        let block = self.layout.block_at_row(vrow);
        if vrow >= self.layout.total_rows() || block.get() >= self.doc.block_count() {
            return caret(u32::try_from(self.doc.text.len()).unwrap_or(u32::MAX));
        }
        let mut rows = Vec::new();
        self.layout.rows_for(&self.doc, block, &mut rows);
        let sub = usize::try_from(vrow.saturating_sub(self.layout.row_start(block))).ok()?;
        let Some(r) = rows.get(sub).map(|r| self.visible_row(r)) else {
            return caret(self.doc.node_for_block(block).doc.end);
        };
        // A row that holds no byte: the gap a block owns below its text (or
        // the bottom margin), a card's rule, an image's art. The gap row is
        // empty AT THE BLOCK'S START, so taking it at face value ended a
        // drag released under a paragraph at the paragraph's first byte.
        // It is the end of the text above it in the block; art with no text
        // above it is the block's start, and the gap below art its end.
        if r.doc.is_empty() {
            let above = rows[..sub]
                .iter()
                .rev()
                .map(|r| self.visible_row(r))
                .find(|r| !r.doc.is_empty());
            let below_content = sub >= self.layout.content_height(&self.doc, block) as usize;
            return caret(match above {
                Some(a) => a.doc.end,
                None if below_content => self.doc.node_for_block(block).doc.end,
                None => r.doc.start,
            });
        }
        let at_start = match side {
            Side::Start => true,
            Side::End => false,
            Side::Col => {
                let (block_x, _) = self.block_span_x(block);
                col < block_x.saturating_add(r.indent)
            }
        };
        caret(if at_start { r.doc.start } else { r.doc.end })
    }

    /// How far outside the text rows a dragging pointer is: negative rows
    /// above the text, positive below, `0` inside it. This is what drives
    /// drag autoscroll — a drag could only ever select what was on screen,
    /// because crossterm reports nothing while the pointer is held still on
    /// the status row, so a selection longer than a screen could not be
    /// made at all.
    ///
    /// Row 0 counts as above when the text starts there (a window too short
    /// for the top margin): a pointer cannot leave the terminal, so the
    /// edge row is the only way to say "further up".
    #[must_use]
    pub fn drag_edge(&self, row: u16) -> i32 {
        let top = self.text_y();
        let bottom = top + self.text_h(); // first row below the text
        if row < top {
            -i32::from(top - row)
        } else if row >= bottom {
            i32::from(row - bottom) + 1
        } else if row == 0 {
            -1
        } else {
            0
        }
    }

    /// Where a left press that is not on a character starts a selection.
    ///
    /// `doc_span_at` first, then the same clamps a release gets, so a drag
    /// can begin wherever it could end. A press on the blank gap row between
    /// paragraphs, or right of a short line, used to start nothing — only
    /// the margin did — and the drag that followed selected nothing.
    ///
    /// - Left of a row's text: that row's start, `(start, start)`.
    /// - Right of it: that row's end, `(end, end)`.
    /// - On the gap row between two blocks: the INVERTED pair `(start of
    ///   the next block, end of this one)`. The selection is
    ///   `min(anchor.0, at.0)..max(anchor.1, at.1)`, so a drag down starts at
    ///   the next block and a drag up ends at this one — the boundary in the
    ///   drag's direction, and never the blank between. `SelectRelease`
    ///   reads an inverted anchor as "not on text": a click on the gap under
    ///   a heading must not fold it.
    ///
    /// `None` on chrome — above or below the text rows, the scrollbar
    /// column — and below the last block, where there is nothing to start
    /// from.
    #[must_use]
    pub fn doc_press_at(&self, col: u16, row: u16) -> Option<(u32, u32)> {
        if let Some(span) = self.doc_span_at(col, row) {
            return Some(span);
        }
        let top = self.text_y();
        if row < top || row >= top + self.text_h() || col >= self.cols.saturating_sub(1) {
            return None;
        }
        let vrow = self.view.scroll_row + u32::from(row - top);
        let block = self.layout.block_at_row(vrow);
        if block.get() >= self.doc.block_count() {
            return None;
        }
        let mut rows = Vec::new();
        self.layout.rows_for(&self.doc, block, &mut rows);
        let sub = usize::try_from(vrow.saturating_sub(self.layout.row_start(block))).ok()?;
        let r = self.visible_row(rows.get(sub)?);
        if !r.doc.is_empty() {
            let (block_x, _) = self.block_span_x(block);
            let left = col < block_x.saturating_add(r.indent);
            let b = if left { r.doc.start } else { r.doc.end };
            return Some((b, b));
        }
        // Only the gap BELOW a block's content; art and card rules hold no
        // text to start from.
        if sub < self.layout.content_height(&self.doc, block) as usize {
            return None;
        }
        // The next block ON SCREEN: a folded one has no rows, so the block
        // that owns the row after this one's last is the next visible one.
        let next = self
            .layout
            .block_at_row(self.layout.row_start(block) + self.layout.height(block));
        if next.get() <= block.get() || next.get() >= self.doc.block_count() {
            return None;
        }
        let end = rows[..sub]
            .iter()
            .rev()
            .map(|r| self.visible_row(r))
            .find(|r| !r.doc.is_empty())
            .map_or(self.doc.node_for_block(block).doc.end, |r| r.doc.end);
        Some((self.doc.node_for_block(next).doc.start, end))
    }

    /// Effective pan is clamped against the current viewport on every use.
    #[must_use]
    pub fn table_offset(&self, block: BlockIdx) -> u32 {
        if !self.wrap_tables {
            return 0;
        }
        self.table_offsets
            .get(&block)
            .copied()
            .unwrap_or(0)
            .min(self.table_max_offset(block))
    }

    #[must_use]
    pub fn table_max_offset(&self, block: BlockIdx) -> u32 {
        if block.get() >= self.doc.block_count() {
            return 0;
        }
        let node = self.doc.node_for_block(block);
        let NodeKind::Table { cols, .. } = &node.kind else {
            return 0;
        };
        let total = cols.iter().fold(0u32, |a, &w| a + u32::from(w))
            + 3 * cols.len().saturating_sub(1) as u32;
        let available = self.block_span_x(block).1.saturating_sub(node.indent);
        total.saturating_sub(u32::from(available))
    }

    #[must_use]
    pub fn visible_row(&self, row: &carrel_core::Row) -> carrel_core::Row {
        if self.wrap_tables
            && matches!(
                self.doc.node_for_block(row.block).kind,
                NodeKind::Table { .. }
            )
        {
            crate::layout::clipped_row(
                &self.doc,
                row,
                self.table_offset(row.block),
                self.block_span_x(row.block).1,
            )
        } else {
            row.clone()
        }
    }

    /// A watched file or a live pipe can receive more text. A finished
    /// pathless document has no source of updates to follow.
    #[must_use]
    pub fn can_follow(&self) -> bool {
        !self.is_home() && (self.is_live_pipe() || self.file.is_some())
    }

    #[must_use]
    pub fn searching(&self) -> bool {
        matches!(self.mode, Mode::Search { .. })
    }

    /// §3.5: rebuild the derived layer, then restore position from the anchor.
    pub fn on_resize(&mut self, cols: u16, rows: u16) {
        // A peek is drawn at the cell its mark was clicked at, and after a
        // reflow the mark is somewhere else.
        self.peek = None;
        // Preserve a visible search destination when a narrower viewport
        // would otherwise clip it. A manually hidden match stays hidden.
        let visible_match = self
            .matches
            .as_ref()
            .and_then(|m| m.current.map(|i| m.ranges[i].start))
            .filter(|&byte| {
                let b = self.doc.block_at_doc(DocByte(byte));
                if !self.wrap_tables
                    || self.layout.height(b) == 0
                    || !matches!(self.doc.node_for_block(b).kind, NodeKind::Table { .. })
                {
                    return false;
                }
                let mut rows = Vec::new();
                self.layout.rows_for(&self.doc, b, &mut rows);
                rows.iter().enumerate().any(|(i, row)| {
                    let y = self.layout.row_start(b) + i as u32;
                    y >= self.view.scroll_row
                        && y < self.view.scroll_row + u32::from(self.text_h())
                        && self.visible_row(row).doc.contains(&byte)
                })
            });
        self.cols = cols;
        self.rows = rows;
        self.relayout();
        let menu_rows = self.menu_rows();
        if let Some(menu) = &mut self.menu {
            menu.top = menu.first(cols, menu_rows);
        }
        if let Some(byte) = visible_match {
            self.reveal_table_byte(byte);
        }
    }

    /// Rebuild layout — including image row-heights recomputed from stored
    /// dimensions at the current width — and restore the reading position.
    ///
    /// Lay out every math block in the document, both forms, once.
    ///
    /// A block whose LaTeX will not parse is simply absent from the map, which
    /// is the literal-source fallback: a reader must never show a parse error
    /// where the document expected an equation.
    fn rebuild_math_art(&mut self) {
        self.math_art.clear();
        for i in 0..self.doc.block_count() {
            let b = BlockIdx(i as u32);
            let node = self.doc.node_for_block(b);
            if !matches!(node.kind, NodeKind::Math) {
                continue;
            }
            let src = &self.doc.text[node.doc.start as usize..node.doc.end as usize];
            let Some(expr) = carrel_core::math::parse(src) else {
                continue;
            };
            // Take the honest refusal rather than the encoded one: art over
            // the size or depth budget is the same outcome as art that would
            // not parse — absent from the map, rendered as literal source.
            // `lay_out` stays total for callers that want a box regardless,
            // but it has to encode "no fit" as a `u16::MAX`-wide blank, and
            // this is the one caller that can just decline.
            let (Some(display), Some(inline)) = (
                math_art::try_lay_out(&expr, math_art::Mode::Display),
                math_art::try_lay_out(&expr, math_art::Mode::Inline),
            ) else {
                continue;
            };
            self.math_art.insert(b, MathArt { display, inline });
        }
    }

    /// Which form of a math block fits `avail` display columns.
    ///
    /// The ladder, in order: display art -> the inline single-row form -> the
    /// literal LaTeX source. Nothing is ever clipped into nonsense, and the
    /// fallback is a designed outcome rather than an error path.
    #[must_use]
    pub fn math_form(&self, block: BlockIdx, avail: u16) -> MathForm {
        let Some(art) = self.math_art.get(&block) else {
            return MathForm::Source;
        };
        if !self.show_rendered {
            return MathForm::Source;
        }
        if art.display.width <= avail {
            MathForm::Display
        } else if art.inline.width <= avail {
            MathForm::Inline
        } else {
            MathForm::Source
        }
    }

    /// Row count for a math block, or `None` when it renders as source and so
    /// takes its height from ordinary text wrapping.
    ///
    /// Paint MUST read `math_form` too, or height and paint disagree -- the
    /// same reason `with_images` runs the row pass's own functions.
    /// What the footnote box is laid out with: the page's hyphenation, and
    /// the page's drawn math, so the box shows what the page shows.
    #[must_use]
    pub fn peek_fit(&self) -> crate::peek::Fit<'_> {
        crate::peek::Fit {
            hy: self.hyphenation(),
            drawn: Some(self),
        }
    }

    /// The rows a footnote box may use: the page's, from the top of the
    /// text to the first row of the footer. Every question about the box —
    /// where it is, what it shows, whether it scrolls — is asked on these
    /// rows, so the keys, the paint and the hit-test cannot disagree.
    #[must_use]
    pub fn peek_page(&self) -> std::ops::Range<u16> {
        let top = self.text_y();
        top..top.saturating_add(self.text_h()).min(self.rows)
    }

    /// Whether an open footnote box is on screen. A box too big for the
    /// page is not painted, and a box nobody can see owns no keys: Enter,
    /// `q` and the footer all ask this, never `peek.is_some()`.
    #[must_use]
    pub fn peek_drawn(&self) -> bool {
        self.peek.as_ref().is_some_and(|p| {
            crate::peek::is_drawn(p.zone(&self.doc, self.peek_fit(), self.cols, self.peek_page()))
        })
    }

    /// How many rows the open footnote box shows, when it is drawn and the
    /// footnote is longer than it — the one condition under which the
    /// scroll keys are the box's ([`crate::peek::Peek::scrolls`]).
    #[must_use]
    pub fn peek_scrolls(&self) -> Option<usize> {
        self.peek
            .as_ref()?
            .scrolls(&self.doc, self.peek_fit(), self.cols, self.peek_page())
    }

    /// `a`, an action the reader's keymap made of a key, as an open
    /// footnote box reads it.
    ///
    /// While the box says there is more of the footnote, the keys that
    /// scroll the page scroll the box instead, by the box's own measure: a
    /// line is a row, a page is the rows it shows, half a page half that,
    /// and the start and end are the footnote's. The ends clamp — a further
    /// `↓` at the bottom stays put rather than closing the box and moving
    /// the page, which a held key would otherwise do the instant the
    /// footnote ran out. Everything else, and every key over a box that
    /// fits, is returned as it came: it closes the box and then happens.
    ///
    /// `42G` is not a scroll but a destination — a line of the document —
    /// so it goes there. Keyboard only: the wheel and the scrollbar beside
    /// the box are the page's, and never come through here.
    #[must_use]
    pub fn peek_key(&self, a: Action) -> Action {
        let Some(shown) = self.peek_scrolls() else {
            return a;
        };
        let page = i32::try_from(shown).unwrap_or(i32::MAX).max(1);
        Action::PeekScroll(match a {
            Action::Scroll(Span::Line, n) => n,
            Action::Scroll(Span::HalfPage, n) => n.saturating_mul((page / 2).max(1)),
            Action::Scroll(Span::Page, n) => n.saturating_mul(page),
            Action::GoToStart => -i32::MAX,
            Action::GoToEnd => i32::MAX,
            _ => return a,
        })
    }

    fn math_rows(&self, block: BlockIdx, avail: u16) -> Option<u32> {
        let art = self.math_art.get(&block)?;
        match self.math_form(block, avail) {
            MathForm::Display => Some(u32::try_from(art.display.rows.len()).unwrap_or(u32::MAX)),
            MathForm::Inline => Some(1),
            MathForm::Source => None,
        }
    }

    /// How the open document's prose is hyphenated: the reader's preference,
    /// then the document's language: the one its frontmatter names, or
    /// English when it names none and reads as English. A language with no
    /// patterns is left alone rather than divided by another's.
    #[must_use]
    pub fn hyphenation(&self) -> carrel_core::Hyphenation {
        if self.hyphenate {
            carrel_core::hyphenation_for(&self.doc)
        } else {
            carrel_core::Hyphenation::Off
        }
    }

    /// Open at a place the command line named: `PLAN.md:42`, `README.md#install`.
    /// Called after the saved position is restored, because a place asked for
    /// outranks a place remembered.
    pub fn start_at(&mut self, start: &crate::cli::Start) {
        match start {
            crate::cli::Start::Line(n) => jump_to_line(self, *n),
            crate::cli::Start::Fragment(f) => {
                jump_to_fragment(self, f);
            }
        }
    }

    /// What is collapsed, in words that outlive this parse.
    ///
    /// `folded` holds node ids, which index one parse and mean nothing to
    /// the next. A heading is named by its `#fragment` — the slug a link to
    /// it would use, duplicates numbered — and a `<details>` by its place
    /// and its summary. Both survive an edit elsewhere in the file; a
    /// section that was renamed or removed is simply not found again, and
    /// comes back expanded.
    #[must_use]
    pub fn fold_keys(&self) -> Vec<String> {
        // The slugs are asked for ONCE. Asking per heading made this
        // quadratic and its inverse below cubic: a reload of a document with
        // 800 collapsed sections took 27 seconds.
        let mut keys: Vec<String> = if self.folded.is_empty() {
            Vec::new()
        } else {
            self.doc
                .heading_slugs()
                .into_iter()
                .filter(|(id, _)| self.folded.contains(id))
                .map(|(_, slug)| format!("h:{slug}"))
                .collect()
        };
        for &i in &self.folded_details {
            if let Some(region) = self.doc.details.get(i as usize) {
                let summary =
                    &self.doc.text[region.summary.start as usize..region.summary.end as usize];
                keys.push(format!("d:{i}:{}", summary.trim()));
            }
        }
        keys
    }

    /// Collapse what `keys` name, where this parse still has it. Says
    /// whether anything changed; the caller lays out.
    fn apply_fold_keys(&mut self, keys: &[String]) -> bool {
        let mut changed = false;
        if keys.is_empty() {
            return false;
        }
        let by_slug: HashMap<String, carrel_core::NodeId> = self
            .doc
            .heading_slugs()
            .into_iter()
            .map(|(id, slug)| (slug, id))
            .collect();
        for key in keys {
            if let Some(slug) = key.strip_prefix("h:") {
                if let Some(&id) = by_slug.get(slug) {
                    changed |= self.folded.insert(id);
                }
            } else if let Some(rest) = key.strip_prefix("d:")
                && let Some((i, summary)) = rest.split_once(':')
                && let Ok(i) = i.parse::<u32>()
                && let Some(region) = self.doc.details.get(i as usize)
                && self.doc.text[region.summary.start as usize..region.summary.end as usize].trim()
                    == summary
            {
                changed |= self.folded_details.insert(i);
            }
        }
        changed
    }

    /// The layout for a document that has just replaced the last one.
    ///
    /// **Every opener ends here, after the per-document facts are in place**
    /// (`has_headings`, the math art, the cleared folds), and none builds a
    /// layout of its own. They used to: each constructed a plain one on the
    /// spot — no math heights, cards whatever the reader's table mode was —
    /// and only a later resize or an arriving image replaced it, so a file
    /// reached from the home screen was laid out differently from the same
    /// file named on the command line. One function cannot disagree with
    /// itself.
    fn lay_out_new_document(&mut self) {
        self.peek = None;
        // Only a mark that HAS a footnote is a button. `[^a-z]` in a
        // sentence about regular expressions reads as a reference too, and
        // a button whose whole answer is "there is no footnote" is worse
        // than plain text.
        let defined: std::collections::HashSet<Box<str>> = self
            .doc
            .footnote_defs()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        self.footnote_marks = self
            .doc
            .footnote_refs()
            .into_iter()
            .filter(|(name, _)| defined.contains(name))
            .map(|(name, at)| (at, u32::try_from(name.len() + 3).unwrap_or(u32::MAX)))
            .collect();
        self.card_tags = card_tags(&self.doc);
        let tasks = self.doc.tasks();
        self.task_counts = (
            u32::try_from(tasks.iter().filter(|t| t.done).count()).unwrap_or(u32::MAX),
            u32::try_from(tasks.len()).unwrap_or(u32::MAX),
        );
        self.relayout();
    }

    /// **Image dimension arrival is just another reflow.** The anchor
    /// machinery that keeps a resize stable keeps this stable too; nothing
    /// about it is a special case.
    pub fn relayout(&mut self) {
        // Images, diagrams and math art are *bleed* kinds — their width is
        // intrinsic to the content, not to the reading measure — so they size
        // against the block's own budget, which is ALSO the width paint gives
        // them (`layout::block_width`, read back by `block_span_x`). Sizing
        // them against the whole bleed scaled a picture into a rect narrower
        // than its rows assumed, and chose a math form paint then disagreed
        // with.
        let w = self.bleed_w();
        let measure = self.text_w();
        let budget = |b: &BlockIdx| {
            let node = self.doc.node_for_block(*b);
            crate::layout::block_width(&node.kind, w, measure).saturating_sub(node.indent)
        };
        let mut block_rows: HashMap<BlockIdx, u32> = self
            .image_dims
            .iter()
            .map(|(b, px)| {
                let avail = budget(b).max(1);
                (*b, crate::images::rows_for_dims(*px, self.font_px, avail))
            })
            .collect();
        // A rendered diagram is, layout-wise, an image whose rows happen to
        // be text: same height-override channel, same reflow machinery.
        if self.show_rendered {
            for (b, art) in &self.diagram_art {
                block_rows.insert(*b, u32::try_from(art.len()).unwrap_or(u32::MAX));
            }
            // Math art rides the same channel. Which FORM is chosen depends on
            // the width, but neither form is recomputed here -- see math_form.
            for b in self.math_art.keys() {
                let avail = budget(b);
                if let Some(rows) = self.math_rows(*b, avail) {
                    block_rows.insert(*b, rows);
                }
            }
        }
        self.layout = Layout::with_hidden(
            &self.doc,
            w,
            measure,
            block_rows,
            self.wrap_tables,
            &self.hidden_blocks(),
            self.hyphenation(),
        );
        self.view.restore(&self.doc, &self.layout, self.text_h());
        // Matches and `matches.current` are untouched. That is the whole point.
    }

    fn rerun_search(&mut self) {
        let Mode::Search { input, .. } = &self.mode else {
            return;
        };
        if input.is_empty() {
            self.matches = None;
            return;
        }
        // `flexible_ws` is on: someone searching a phrase they can SEE must
        // match across the author's hard-wrapped source line.
        self.matches = Some(search(&self.doc, input, true));
    }
}

/// The document written most recently among `entries` since `since`, other
/// than the one being read — and how many more there were.
///
/// `reading` is canonical. A walk spells paths from its root, so each
/// candidate is canonicalized before it is compared; that is one call per
/// NEW file, which is almost always none.
///
/// Written after `since` and not after `now`. A file dated in the future —
/// a skewed clock, a shared mount, an unpacked archive — is newer than any
/// moment the reader can dismiss it at, so it was announced as just changed,
/// again, a few seconds after every `Esc`, for as long as carrel ran.
#[must_use]
pub fn newest_sibling(
    entries: &[crate::scan::Entry],
    reading: &Path,
    since: std::time::SystemTime,
    now: std::time::SystemTime,
) -> Option<Sibling> {
    let mut newer: Vec<&crate::scan::Entry> = entries
        .iter()
        .filter(|e| e.mtime > since && e.mtime <= now)
        .filter(|e| e.path.canonicalize().map_or(true, |c| c != reading))
        .collect();
    newer.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| a.path.cmp(&b.path)));
    let first = newer.first()?;
    Some(Sibling {
        path: first.path.clone(),
        more: u32::try_from(newer.len() - 1).unwrap_or(u32::MAX),
    })
}

/// The lists `c` and `X` step through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepKind {
    Change,
    Task,
    OpenTask,
}

/// One block's identity for change detection: everything about it a reader
/// can see, and nothing that merely moves with the text around it.
///
/// The text alone missed the change an agent working down a plan makes most
/// — `- [ ]` becoming `- [x]` lives in the item's marker, not its text — and
/// with it a renumbered item, a heading that changed level, a fence that
/// changed language and a link pointed somewhere else. Offsets are left out
/// on purpose: they shift whenever anything earlier in the file does.
/// [`block_hash`] for every block, in order.
/// The reading place and bookmark carriers of the last document in which
/// a reload found them, and what the reader's anchor and marks were after
/// that reload — so a later reload can tell whether the reader has moved
/// since, and only uses the held place if not.
#[derive(Debug, Clone)]
struct ReloadHold {
    /// Oldest first, at most [`HOLD_PLACES`].
    places: Vec<crate::state::Place>,
    carriers: Option<Vec<(crate::state::Kept, crate::state::Place)>>,
    anchor: u32,
    marks: Vec<u32>,
}

/// Whether `p` kept its block and `doc` still has it. A place with no block
/// kept (one taken in an empty document) has nothing to find.
fn kept_found(p: crate::state::Place, doc: &Document) -> bool {
    matches!(p, crate::state::Place::Src { block: Some(_), .. }) && p.finds_its_block(doc)
}

/// A selection in progress, carried across a re-parse: the old text up to
/// its far end (to tell an append from an edit) and a kept place for each
/// of its ends.
struct DragCarrier {
    prefix: String,
    anchor: (u32, u32),
    selection: Option<std::ops::Range<u32>>,
    places: [crate::state::Place; 4],
    /// What to add back to the two end places, each kept at the last
    /// character its range holds: that character's length in bytes, or 0
    /// for an empty range.
    ends: [u32; 2],
}

/// How many unfound places a reload hold keeps: the reader's own and the
/// latest few.
const HOLD_PLACES: usize = 4;

/// The places a reload hold keeps after a read that found none of them:
/// every place since the last one found, not only the first. Edit the
/// paragraph being read, delete it, undo the delete, and the reader who
/// never moved belongs on the EDITED paragraph — a place only the middle
/// read had. A few are enough; the oldest, the reader's own, is kept.
fn hold_places(
    mut held: Vec<crate::state::Place>,
    fresh: crate::state::Place,
) -> Vec<crate::state::Place> {
    if matches!(fresh, crate::state::Place::Src { block: Some(_), .. }) && !held.contains(&fresh) {
        held.push(fresh);
    }
    if held.len() > HOLD_PLACES {
        held.drain(1..held.len() - (HOLD_PLACES - 1));
    }
    held
}

fn block_hashes(doc: &Document) -> Vec<u64> {
    (0..doc.block_count())
        .map(|i| block_hash(doc, BlockIdx(i as u32)))
        .collect()
}

fn block_hash(doc: &Document, b: BlockIdx) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let node = doc.node_for_block(b);
    std::mem::discriminant(&node.kind).hash(&mut h);
    match &node.kind {
        NodeKind::Heading { level } => level.hash(&mut h),
        NodeKind::CodeBlock { lang } => lang.hash(&mut h),
        _ => {}
    }
    if let Some(prefix) = &node.prefix {
        prefix.text.hash(&mut h);
    }
    for link in node.inlines.iter().filter_map(|i| i.link) {
        doc.links.get(link.0 as usize).hash(&mut h);
    }
    doc.block_text(b).hash(&mut h);
    h.finish()
}

/// How many blocks of each identity a document has.
fn block_census(doc: &Document) -> HashMap<u64, u32> {
    let mut census = HashMap::new();
    for i in 0..doc.block_count() {
        *census
            .entry(block_hash(doc, BlockIdx(i as u32)))
            .or_insert(0) += 1;
    }
    census
}

/// Refuse documents whose byte offsets cannot fit the position type.
///
/// Every position in this system is a `u32` byte offset **by design**
/// (architecture.md (private notes repo) §1.3); a ≥ 4 GiB file would silently truncate
/// every offset and corrupt search, layout, and provenance. Refusing loudly
/// beats corrupting quietly — and a 4 GiB "markdown file" is not a document,
/// it is a mistake.
pub fn check_document_size(path: &Path) -> std::io::Result<()> {
    let meta = std::fs::metadata(path)?;
    // A FIFO, /dev/zero and most of /proc all report length zero, so the
    // size guard passed and the unbounded read behind it ran anyway. Reading
    // a FIFO blocked FOREVER with the terminal already in raw mode, the
    // alternate screen up and the event loop stalled — no keystroke could
    // reach it, and killing it from another terminal used to leave the
    // terminal wrecked as well. `/dev/zero` read until the OOM killer came.
    // A markdown link is untrusted input, so `[x](./pipe.md)` was enough.
    // A folder is the commonest of these, and "a pipe or device would
    // block" was the wrong thing to tell someone who typed `carrel . TODO`.
    if meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::IsADirectory,
            "this is a folder, not a document — `carrel FOLDER` lists the \
             markdown in it",
        ));
    }
    if !meta.is_file() {
        return Err(std::io::Error::other(
            "not a regular file — carrel reads documents, and a pipe or \
             device would block the reader with no way out",
        ));
    }
    let len = meta.len();
    if len >= u64::from(u32::MAX) {
        return Err(std::io::Error::other(format!(
            "file is {len} bytes; carrel documents are limited to 4 GiB \
             because positions are 32-bit byte offsets",
        )));
    }
    Ok(())
}

/// Read a document, enforcing the cap with the READ rather than with a stat
/// taken before it.
///
/// `check_document_size` measures and then something else reads, which leaves
/// a window: a file that grows past 4 GiB in between, or one whose length was
/// never meaningful in the first place. `take` closes both — the same shape
/// `read_stdin_capped` in the binary already uses, whose comment claimed it
/// did "exactly as `check_document_size` does for files" before that was true.
/// One row of the settings pane: what it is called, what it says now, and
/// which config key it writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsRow {
    pub label: &'static str,
    pub value: String,
    pub key: Setting,
}

/// The settings a reader can change from inside carrel.
///
/// Derived per call from the live `App`, never stored — the outline's rule,
/// and for the same reason: a stored copy is a copy that can be wrong.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Theme,
    TextWidth,
    Hyphenate,
    Hints,
    HeadingBar,
    OutlineMargin,
    Titles,
    Preview,
}

/// The preferences the pane offers, in the order it shows them. Not every
/// persisted one: `sort` is set from the file list, and `mouse`, `root` and
/// `place` have no row.
#[must_use]
pub fn settings_rows(app: &App) -> Vec<SettingsRow> {
    let on = |b: bool| if b { "on" } else { "off" }.to_string();
    vec![
        SettingsRow {
            label: "Theme",
            value: app.theme_name.to_string(),
            key: Setting::Theme,
        },
        SettingsRow {
            label: "Text width",
            value: if app.max_width == 0 {
                "the whole window".to_string()
            } else {
                format!("{} columns", app.max_width)
            },
            key: Setting::TextWidth,
        },
        SettingsRow {
            label: "Hyphenate narrow text",
            value: on(app.hyphenate),
            key: Setting::Hyphenate,
        },
        SettingsRow {
            label: "Hint row",
            value: on(app.hints),
            key: Setting::Hints,
        },
        SettingsRow {
            label: "Heading bar",
            value: on(app.breadcrumb),
            key: Setting::HeadingBar,
        },
        SettingsRow {
            label: "Outline in the margin",
            value: on(app.outline_margin),
            key: Setting::OutlineMargin,
        },
        SettingsRow {
            label: "Titles in the file list",
            value: on(app.titles),
            key: Setting::Titles,
        },
        SettingsRow {
            label: "Preview beside the file list",
            value: on(app.preview),
            key: Setting::Preview,
        },
    ]
}

/// The built-in first document.
///
/// Carrel is a reader, so the way to teach it is to hand the reader a page
/// that describes each thing on the page it is describing it on. Offered
/// from the empty-folder dead end, and by `carrel --tutorial`.
pub const WELCOME: &str = include_str!("welcome.md");

/// A note for a document whose name does not say "markdown", or `None`.
///
/// Deliberately quiet for the extensions a reader would expect to work:
/// markdown's own two, and the diff pair carrel adapts on purpose.
fn non_markdown_note(path: &Path) -> Option<String> {
    let ext = path.extension().and_then(|e| e.to_str())?.to_lowercase();
    if matches!(ext.as_str(), "md" | "markdown" | "diff" | "patch") {
        return None;
    }
    Some(format!("reading this .{ext} file as markdown"))
}

// Shared with the desktop reader, which says the same thing in a window.
pub use carrel_state::text::open_failure_reason;

/// The file list's note for a row it could not open: the path as the list
/// shows it (relative to the root), then the reason as a clause of its own.
/// An absolute path filled the row before the file's name was reached, and a
/// narrow row drops the reason first, never the name.
#[must_use]
pub fn cannot_open_note(root: &Path, path: &Path, e: &std::io::Error) -> String {
    let shown = path.strip_prefix(root).unwrap_or(path);
    format!(
        "cannot open {}{}{}",
        crate::plain::shown(shown),
        crate::status::SEP,
        open_failure_reason(e)
    )
}

/// The same reason, as the line the binary prints before exiting 1.
#[must_use]
pub fn explain_open_error(path: &Path, e: &std::io::Error) -> String {
    format!(
        "carrel: {}: {}",
        crate::plain::shown(path),
        open_failure_reason(e)
    )
}

impl crate::peek::Drawn for App {
    fn drawn_rows(&self, block: BlockIdx, avail: u16) -> Option<u32> {
        self.math_rows(block, avail)
    }
}

pub fn read_document(path: &Path) -> std::io::Result<String> {
    read_document_counting(path).map(|(src, _)| src)
}

/// [`read_document`], and how many invalid UTF-8 sequences were replaced.
///
/// By the same rule a pipe is read by ([`crate::text::decode_document`]):
/// a stray Latin-1 byte becomes U+FFFD rather than refusing the whole file,
/// and only what looks binary is "not text".
pub fn read_document_counting(path: &Path) -> std::io::Result<(String, usize)> {
    use std::io::Read as _;
    check_document_size(path)?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(u64::from(u32::MAX))
        .read_to_end(&mut bytes)?;
    crate::text::decode_document(bytes)
}

/// What the status bar says when a document's bytes were not all UTF-8.
#[must_use]
pub fn replaced_note(replaced: usize) -> Option<String> {
    match replaced {
        0 => None,
        1 => Some("1 stray byte was not UTF-8 and shows as \u{FFFD}".into()),
        n => Some(format!(
            "{n} stray bytes were not UTF-8 and show as \u{FFFD}"
        )),
    }
}

/// The one transition. Pure state, no drawing and no terminal.
///
/// The first margin-outline row to paint, so the current section stays on
/// screen in a document with more headings than rows.
///
/// Paint and hit-testing both call this — one derivation, both ways.
#[must_use]
pub fn margin_first(rows: &[(BlockIdx, u8, bool)], height: usize) -> usize {
    if rows.len() <= height {
        return 0;
    }
    let cur = rows.iter().rposition(|(_, _, here)| *here).unwrap_or(0);
    // Keep the current section roughly centred once the list scrolls.
    let half = height / 2;
    cur.saturating_sub(half).min(rows.len() - height)
}

/// The backlinks pane's state: what has arrived, and where the cursor is.
#[derive(Debug, Default)]
pub struct Backlinks {
    pub rows: Vec<crate::links::Backlink>,
    pub selected: usize,
    /// The query finished — the difference between "none yet" and "none".
    pub done: bool,
    /// The folder searched, which the rows' paths are shown relative to.
    pub root: Option<PathBuf>,
    /// The search stopped at its cap: `rows` are the first found, not all.
    pub capped: bool,
}

/// One row of the forward-links pane: a destination this document points
/// at. `target` is `Some` when it resolves to a local file — wikilinks
/// through the same resolver the reader uses, relative links against the
/// document's own directory — and `None` for anything external, which a
/// reader that never fetches will show but not open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwardRow {
    pub dest: String,
    /// The link's visible text, when it has one and differs from the dest.
    pub label: Option<String>,
    pub target: Option<PathBuf>,
}

/// The forward-links pane: derived in one pass at open time — every link is
/// already in memory, so unlike backlinks there is nothing to stream.
#[derive(Debug, Default)]
pub struct Forward {
    pub rows: Vec<ForwardRow>,
    pub selected: usize,
}

/// Parse, adapting a raw diff into markdown first when this document is
/// allowed to be one.
///
/// **The one place the diff policy lives.** `diff_ok` is set by whoever
/// opened the document: true for a pipe and for `.diff`/`.patch`, false for a
/// `.md` file — so a markdown document *about* diffs can never be mangled by
/// the sniffer, which is the entire safety argument. `--diff` / `--no-diff`
/// override it for the run.
#[must_use]
pub fn adapt(src: &str, diff_ok: bool) -> Document {
    if diff_ok && carrel_core::looks_like_diff(src) {
        Document::parse(&carrel_core::to_markdown(src))
    } else {
        Document::parse(src)
    }
}

/// Change the highlighted setting, and write it to the config file.
///
/// Every row here already had a key and a menu row; what it did not have was
/// anywhere a reader could SEE the current value, or learn that a config
/// file exists at all. So this deliberately reuses the existing actions
/// rather than duplicating their persistence: one writer per setting.
fn adjust_setting(app: &mut App, d: i32) -> Outcome {
    let Some(at) = app.settings else {
        return Outcome::Idle;
    };
    let Some(row) = settings_rows(app).get(at).cloned() else {
        return Outcome::Idle;
    };
    match row.key {
        Setting::Theme => {
            // The palette belongs to the event loop, which owns the one
            // global `theme.rs` slot; `update` can only ask.
            app.theme_cycle = true;
        }
        // Enter and a click only ever step UP, and the widest setting was
        // a dead end from the pane, whose keys for narrower it never
        // names: from the whole window, one more step starts over.
        Setting::TextWidth if d == 1 && app.max_width == 0 => {
            app.max_width = crate::config::MIN_MEASURE - 5;
            step_measure(app, 1);
        }
        Setting::TextWidth => step_measure(app, d),
        Setting::Hyphenate => {
            // No key, like the margin outline: it is a preference set once,
            // and the pane is where preferences are.
            app.hyphenate = !app.hyphenate;
            app.keep_setting(|dir, a| crate::config::save_hyphenate_in(dir, a.hyphenate));
            app.relayout(); // rows break in different places
        }
        Setting::Hints => return update(app, Action::HintsToggle),
        Setting::HeadingBar => return update(app, Action::BreadcrumbToggle),
        Setting::OutlineMargin => {
            // There has never been a key for this one: it was config-only,
            // so the pane is its first way in from inside carrel.
            app.outline_margin = !app.outline_margin;
            app.keep_setting(|dir, a| crate::config::save_outline_margin_in(dir, a.outline_margin));
            app.relayout(); // the gutter's columns come from / return to the text
        }
        Setting::Preview => {
            app.preview = !app.preview;
            let preview = app.preview;
            if let Some(h) = app.home_anywhere_mut() {
                h.show_preview = preview;
            }
            app.keep_setting(|dir, a| crate::config::save_preview_in(dir, a.preview));
        }
        Setting::Titles => {
            app.titles = !app.titles;
            let titles = app.titles;
            if let Some(h) = app.home_anywhere_mut() {
                h.show_titles = titles;
            }
            app.keep_setting(|dir, a| crate::config::save_titles_in(dir, a.titles));
        }
    }
    Outcome::Redraw
}

/// The settings pane's own actions, or `None` if this was not one.
///
/// Lifted out of `update` so that function stays under the line lint; the
/// pane's arms are a self-contained group and read better together.
fn settings_action(app: &mut App, action: Action) -> Option<Outcome> {
    match action {
        Action::WelcomeOpen => {
            app.push_here();
            app.open_welcome();
            return Some(Outcome::Redraw);
        }
        Action::SettingsToggle => {
            app.settings = if app.settings.is_some() {
                None
            } else {
                Some(0)
            };
            return Some(Outcome::Redraw);
        }
        Action::SettingsMove(d) if app.settings.is_some() => {
            let last = settings_rows(app).len().saturating_sub(1);
            let at = app.settings.unwrap_or(0);
            app.settings = Some(if d < 0 {
                at.saturating_sub(d.unsigned_abs() as usize)
            } else {
                at.saturating_add(d.unsigned_abs() as usize).min(last)
            });
            return Some(Outcome::Redraw);
        }
        Action::SettingsPickAt(i) if app.settings.is_some() => {
            let last = settings_rows(app).len().saturating_sub(1);
            app.settings = Some((i as usize).min(last));
            return Some(adjust_setting(app, 1));
        }
        Action::SettingsAdjust(d) if app.settings.is_some() => {
            return Some(adjust_setting(app, d));
        }
        _ => {}
    }
    None
}

/// A chosen folder as the path to keep: absolute and plainly spelled.
///
/// A path typed whole and relative (`sub/leaf/`) was kept as typed — as
/// the list's root, where Backspace then stopped at `sub` for "the top
/// folder", and in the config, where the next start from anywhere else
/// read `saved directory is gone`.
fn rooted(chosen: &Path, cwd: Option<&Path>) -> PathBuf {
    let whole = match cwd {
        Some(cwd) if chosen.is_relative() => cwd.join(chosen),
        _ => chosen.to_path_buf(),
    };
    crate::wiki::fold_lexically(&whole)
}

/// The reading measure, stepped.
///
/// A terminal's font belongs to the emulator, so carrel cannot zoom. What it
/// can change is the column count prose wraps at, which is the thing a
/// reader reaching for `+` actually wants. `0` means OFF — the whole window
/// — and widening past the window lands there rather than on a measure
/// wider than the screen, which would be a measure that silently does
/// nothing.
fn step_measure(app: &mut App, d: i32) {
    const STEP: u16 = 5;
    let full = app.bleed_w();
    let now = if app.max_width == 0 {
        full
    } else {
        app.max_width
    };
    app.max_width = if d > 0 {
        let want = now.saturating_add(STEP);
        if want >= full { 0 } else { want }
    } else {
        now.saturating_sub(STEP).max(crate::config::MIN_MEASURE)
    };
    app.note = Some(if app.max_width == 0 {
        "text width: the whole window".to_string()
    } else {
        format!("text width: {} columns", app.max_width)
    });
    app.keep_setting(|dir, a| crate::config::save_max_width_in(dir, a.max_width));
    app.relayout();
}

/// The two things that are answered before any pane gets a say: a footnote
/// peek, which is open across every state, and the tags page's request,
/// which both screens make. `None` hands the action on.
fn peek_and_tags(app: &mut App, action: Action) -> Option<Outcome> {
    withdraw_tags_request(app, action);
    // A peek is a parenthesis, not a pane: whatever the reader does next
    // closes it, and then happens. Only its own "go there" and a plain
    // dismissal end with it; a clock is not the reader doing something.
    if let Some(peek) = app.peek.take() {
        match action {
            Action::PeekGo => {
                let h = app.text_h();
                if let Some((from, anchor)) = app.location() {
                    app.push_history(from, anchor);
                }
                app.reveal_byte(peek.def, h, Where::Top);
                return Some(Outcome::Redraw);
            }
            Action::Dismiss => return Some(Outcome::Redraw),
            // The wheel over the box, its arrows, or a scroll key while it
            // says there is more (`App::peek_key`) reads on in it; the box
            // stays.
            Action::PeekScroll(delta) => {
                let mut peek = peek;
                let fit = crate::peek::Fit {
                    hy: app.hyphenation(),
                    drawn: Some(&*app),
                };
                peek.scroll(&app.doc, fit, delta, app.cols, app.peek_page());
                app.peek = Some(peek);
                return Some(Outcome::Redraw);
            }
            // Auto-read waits. The box is drawn where its mark was, and a
            // page that scrolled on under it left the box describing a mark
            // that was no longer on screen — besides which, the reader is
            // reading the footnote.
            Action::AutoTick | Action::DragScroll(_) => {
                app.peek = Some(peek);
                return Some(Outcome::Idle);
            }
            Action::MenuHover(_) => app.peek = Some(peek),
            _ => {}
        }
    }
    match action {
        Action::FootnotePeek { at, byte } => Some(open_peek(app, at, byte)),
        Action::HomeTags => Some(request_tags(app, None)),
        Action::TagOpen(byte) => Some(match tag_at(app, byte) {
            Some(tag) => request_tags(app, Some(tag)),
            None => Outcome::Idle, // a tag from a frame the card outlived
        }),
        Action::HomeOpenTags => Some(open_ready_tags(app)),
        _ => None,
    }
}

/// Show the footnote a `[^mark]` refers to, where the mark is.
fn open_peek(app: &mut App, at: (u16, u16), byte: u32) -> Outcome {
    if app.is_home() {
        return Outcome::Idle;
    }
    let Some((name, def)) = footnote_at(&app.doc, byte) else {
        return Outcome::Idle; // a mark from a frame the document outlived
    };
    let Some(def) = def else {
        app.note = Some(format!("[^{name}] has no footnote text in this document"));
        return Outcome::Redraw;
    };
    app.peek = Some(crate::peek::Peek::new(
        &app.doc,
        at,
        def,
        format!("[^{name}]"),
    ));
    // A window too short to draw the box in: say so, and what does work,
    // instead of a click that does nothing at all.
    if !app.peek_drawn() {
        app.peek = None;
        app.note = Some(format!(
            "no room to show [^{name}] here — % goes to the footnote"
        ));
    }
    Outcome::Redraw
}

/// Deliver a paste to the visible text input as one edit. Pasted newlines
/// never act as Enter, and text pasted over the page never becomes commands.
/// Search and filters take one line; the note editor owns multiline text.
pub fn paste_input(app: &mut App, text: &str) -> Outcome {
    if app.blocked_pane().is_some() {
        return Outcome::Idle;
    }
    if app.notes.draft.is_some() {
        crate::annotation_state::paste(app, text);
        return Outcome::Redraw;
    }
    if app.is_home() {
        return paste_on_home(app, text);
    }
    paste_filter_input(app, text)
}

/// Single-line inputs have an implicit cursor at the end. Match the note
/// editor: one Backspace removes one grapheme, including its combining marks.
fn backspace_grapheme(input: &mut String) {
    use unicode_segmentation::UnicodeSegmentation;
    if let Some((start, _)) = input.grapheme_indices(true).next_back() {
        input.truncate(start);
    }
}

/// Where readline's `unix-word-rubout` (Ctrl-W) cuts `before`, the text
/// before a cursor: back over trailing whitespace, then back over the word.
///
/// Over grapheme clusters, the unit Backspace erases, so a word ending in an
/// emoji or a combining accent goes whole and a cluster is never split. A
/// cluster is whitespace only when all of it is. With `path`, a `/` is a
/// boundary too (readline's `unix-filename-rubout`, and what zsh's default
/// `WORDCHARS` does): a typed path has no spaces in it, so in the folder
/// picker the whitespace rule would erase all of `~/notes/drafts/` in one
/// keystroke and make Ctrl-W a second Ctrl-U. The path rule takes `drafts`
/// and leaves `~/notes/`, still a folder with its trailing slash, so the
/// picker lists that folder's children at once — one level up, as a slip
/// of the hand while completing a path wants.
pub(crate) fn rubout_start(before: &str, path: bool) -> usize {
    use unicode_segmentation::UnicodeSegmentation;
    let boundary = |g: &str| g.chars().all(char::is_whitespace) || (path && g == "/");
    let mut cut = before.len();
    let mut clusters = before.grapheme_indices(true).rev().peekable();
    while let Some((at, _)) = clusters.next_if(|(_, g)| boundary(g)) {
        cut = at;
    }
    while let Some((at, _)) = clusters.next_if(|(_, g)| !boundary(g)) {
        cut = at;
    }
    cut
}

/// One erasing key applied to a single-line input whose cursor is at its
/// end: Backspace takes a cluster, Ctrl-W a word, Ctrl-U everything. Every
/// input routes all three through here, so the side effects each input
/// runs after an erase cannot follow one key and miss another.
fn erase_input(input: &mut String, k: SearchKey, path: bool) {
    match k {
        SearchKey::Backspace => backspace_grapheme(input),
        SearchKey::DeleteWord => input.truncate(rubout_start(input, path)),
        SearchKey::Clear => input.clear(),
        SearchKey::Char(_) | SearchKey::Accept | SearchKey::Cancel | SearchKey::Recall(_) => {}
    }
}

fn pasted_line(text: &str) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    const LIMIT: usize = 256;
    // One extra scalar tells us whether the last character joins the limit
    // boundary. Keep work bounded even for a huge paste of combining marks.
    let clean: String = text
        .split(['\n', '\r'])
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .take(LIMIT + 1)
        .collect();
    let mut used = 0;
    clean
        .graphemes(true)
        .take_while(|g| {
            used += g.chars().count();
            used <= LIMIT
        })
        .collect()
}

fn paste_filter_input(app: &mut App, text: &str) -> Outcome {
    let pane = app.pane();
    if !matches!(pane, Some(Pane::Search | Pane::Help | Pane::Outline)) {
        return Outcome::Idle;
    }
    let typed = pasted_line(text);
    let Some(last) = typed.chars().last() else {
        return Outcome::Idle;
    };
    let head = &typed[..typed.len() - last.len_utf8()];
    let action = match pane {
        Some(Pane::Search) => {
            if let Mode::Search { input, .. } = &mut app.mode {
                input.push_str(head);
            }
            Action::SearchKey(SearchKey::Char(last))
        }
        Some(Pane::Help) => {
            app.help
                .as_mut()
                .expect("visible help")
                .filter
                .push_str(head);
            Action::HelpKey(SearchKey::Char(last))
        }
        Some(Pane::Outline) => {
            app.outline
                .as_mut()
                .expect("visible outline")
                .filter
                .push_str(head);
            Action::OutlineKey(SearchKey::Char(last))
        }
        _ => return Outcome::Idle,
    };
    update(app, action)
}

/// Text pasted, or a file dropped, onto the file list.
///
/// Where the list is taking typing — the filter, the search, the folder
/// browser — a paste is typing. Otherwise it is a path: a document opens, a
/// folder becomes the folder being listed, and anything else is said to be
/// nothing rather than guessed at. `PLAN.md:42` opens at the line, as it
/// does on the command line.
pub fn paste_on_home(app: &mut App, text: &str) -> Outcome {
    if app.menu.is_some() || app.settings.is_some() || app.blocked_pane().is_some() {
        return Outcome::Idle;
    }
    if app.help.is_some() {
        return paste_filter_input(app, text);
    }
    let Some(home) = app.home() else {
        return Outcome::Idle;
    };
    if home.mode != HomeMode::Normal {
        // Typed as ONE edit. Replayed a character at a time, each character
        // narrowed the whole list again: a paragraph pasted into the filter
        // of a large folder froze the screen for a quarter of a minute with
        // `Esc` queued behind it. The first line, and no more of it than a
        // name could be.
        let typed = pasted_line(text);
        let Some(last) = typed.chars().last() else {
            return Outcome::Idle;
        };
        let head = &typed[..typed.len() - last.len_utf8()];
        if let Some(h) = app.home_mut() {
            match h.mode {
                HomeMode::Search => h.query.push_str(head),
                HomeMode::Picker => h.picker.typed.push_str(head),
                HomeMode::Filter | HomeMode::Normal => h.filter.push_str(head),
            }
        }
        // The last character goes the way a typed one does, so whatever a
        // keystroke re-derives is re-derived once.
        return update(app, Action::HomeKey(SearchKey::Char(last)));
    }
    let root = home.root.clone();
    let Some(pasted) = crate::cli::pasted_path(text, &root) else {
        app.set_note("that does not look like a file or a folder".into());
        return Outcome::Redraw;
    };
    // A bare name is a name in the folder being listed.
    let pasted = if Path::new(&pasted).is_absolute() {
        pasted
    } else {
        // Folded, so `..` names the parent rather than being carried in
        // the path: the row showed `docs / ..` and `↑` from there went down.
        crate::wiki::fold_lexically(&root.join(&pasted))
            .to_string_lossy()
            .into_owned()
    };
    let (path, start) = crate::cli::split_target(&pasted);
    if path.is_dir() {
        let cached = crate::scan::load_cache(&path);
        if let Some(h) = app.home_mut() {
            h.set_root(path, cached);
        }
        return Outcome::Redraw;
    }
    match app.open_path(&path) {
        Ok(()) => {
            if let Some(start) = start {
                app.start_at(&start);
            }
        }
        Err(e) => app.set_note(format!(
            "cannot open {}: {}",
            path.display(),
            open_failure_reason(&e)
        )),
    }
    Outcome::Redraw
}

/// A pending tags request is withdrawn by whatever the reader does next.
///
/// The scan may take a moment on a large folder, and a document that opened
/// itself over what they had moved on to would be carrel acting on a
/// keystroke they had already taken back. A clock and a pointer passing over
/// a menu are not the reader doing something.
fn withdraw_tags_request(app: &mut App, action: Action) {
    if !matches!(
        action,
        Action::HomeTags
            | Action::TagOpen(_)
            | Action::HomeOpenTags
            | Action::MenuHover(_)
            | Action::AutoTick
            | Action::DragScroll(_)
    ) && app.tags == crate::tags::Request::Wanted
    {
        app.tags = crate::tags::Request::Idle;
        app.tags_focus = None;
        // The note said it was reading. It is not any more.
        app.note = None;
        if let Some(h) = app.home_mut() {
            h.note = None;
        }
    }
}

/// Ask for the folder's tags. No I/O here — the event loop reads the files
/// on a thread and answers with [`Action::HomeOpenTags`].
fn request_tags(app: &mut App, focus: Option<String>) -> Outcome {
    if !app.tags_readable() {
        app.set_note(if app.tags_root().is_some() {
            "no documents here to read tags from".into()
        } else {
            "there is no folder here to read tags from".into()
        });
        return Outcome::Redraw;
    }
    app.tags = crate::tags::Request::Wanted;
    app.tags_focus = focus;
    app.set_note("reading tags…".into());
    Outcome::Redraw
}

/// The tag written at `byte`: an inline `#tag` in the body, or one on the
/// open document's metadata card.
fn tag_at(app: &App, byte: u32) -> Option<String> {
    if app.doc.block_count() == 0 {
        return None;
    }
    if let Some(tag) = app.doc.tag_at(byte) {
        return Some(tag.to_string());
    }
    let i = app.card_tags.partition_point(|(r, _)| r.end <= byte);
    app.card_tags
        .get(i)
        .filter(|(r, _)| r.contains(&byte))
        .map(|(_, tag)| tag.clone())
}

/// Where each tag on a metadata card is written, as doc bytes, in order —
/// [`App::card_tags`]. One pass over the blocks and one reading of each
/// card, at the document's arrival.
fn card_tags(doc: &Document) -> Vec<(std::ops::Range<u32>, String)> {
    let mut out = Vec::new();
    for b in 0..doc.block_count() {
        let block = BlockIdx(u32::try_from(b).unwrap_or(u32::MAX));
        let node = doc.node_for_block(block);
        let NodeKind::Metadata { format, .. } = node.kind else {
            continue;
        };
        let at = |i: usize| node.doc.start + u32::try_from(i).unwrap_or(u32::MAX);
        out.extend(
            crate::tags::spans(doc.block_text(block), format)
                .into_iter()
                .map(|(r, tag)| (at(r.start)..at(r.end), tag)),
        );
    }
    out
}

/// The scan finished: open what it found, or say why there is nothing to.
fn open_ready_tags(app: &mut App) -> Outcome {
    let crate::tags::Request::Ready(index) = std::mem::take(&mut app.tags) else {
        return Outcome::Idle;
    };
    let focus = app.tags_focus.take();
    // Whatever comes next — a page or a reason there is none — the
    // "reading tags…" note has been answered.
    app.note = None;
    if let Some(h) = app.home_mut() {
        h.note = None;
    }
    let Some(root) = app.tags_root() else {
        return Outcome::Idle;
    };
    if index.tagged.is_empty() {
        // A dead end says why, and what would change it.
        app.set_note(format!(
            "no tags — none of the {} here has `tags:` in its frontmatter or a #tag in its text",
            if index.read == 1 {
                "1 document".to_string()
            } else {
                format!("{} documents", index.read)
            }
        ));
        return Outcome::Redraw;
    }
    // From the reader this is a departure like any other: Back returns.
    let from = if app.is_home() { None } else { app.location() };
    app.open_tags(&root, &index);
    if let Some((from, anchor)) = from {
        app.push_history(from, anchor);
    }
    if let Some(tag) = focus {
        app.focus_tag(&index, &tag);
    }
    Outcome::Redraw
}

fn auto_read_toggle(app: &mut App) -> Outcome {
    app.auto_read = !app.auto_read;
    if app.auto_read {
        app.following = false;
    }
    app.note = Some(if app.auto_read {
        "auto-read on — scroll to stop it".into()
    } else {
        "auto-read off".into()
    });
    Outcome::Redraw
}

/// The one exception to "no I/O" is [`Action::HomeOpen`], which must read the
/// file it is opening. Everything else is arithmetic over state.
pub fn update(app: &mut App, action: Action) -> Outcome {
    if let Some(outcome) = close_beside(app, action).or_else(|| blocked_action(app, action)) {
        return outcome;
    }
    // A click is a press and a release, and the release arrives as an action
    // of its own. With no press pending and nothing selected it is the tail
    // of a click that ALREADY acted — on a link, a footnote mark, a button —
    // and it is not "the next thing the reader did". Treated as one, it
    // cleared the note its own press had just produced: "cannot open …" and
    // "copied …" were on screen for as long as the button was held down.
    // And an opener the open pane refuses is likewise nothing the reader
    // did: one modal thing at a time (see `refuses`, which REPLACES the
    // pane instead when the opener is a plain one).
    if stale_release(app, action) || refuses(app, action) {
        return Outcome::Idle;
    }
    // The first-run invitation goes as soon as the reader does anything at
    // all — it exists to be acted on, and a line that stays after you have
    // acted is noise. Moving the pointer is not acting, and neither is a
    // clock; everything else is. First, so that even an action that returns
    // early below still counts as having been done.
    app.first_run &= matches!(
        action,
        Action::Hover(_) | Action::MenuHover(_) | Action::AutoTick | Action::DragScroll(_)
    );
    // A click's fold is undone only by the press that completes it as a
    // double-click; anything else in between — a menu's "Select word"
    // included — means the click stood.
    if !matches!(
        action,
        Action::SelectWord(_) | Action::Hover(_) | Action::AutoTick | Action::DragScroll(_)
    ) {
        app.click_fold = None;
    }
    // The pointer's cell is pure decoration, so it is answered before any
    // modal state gets a say: hover must never be able to change what a
    // menu or a pane would do.
    if let Action::Hover(at) = action {
        app.hover = Some(at);
        return Outcome::Redraw;
    }
    if let Some(outcome) = peek_and_tags(app, action) {
        return outcome;
    }
    if app.lightbox.is_some() {
        return lightbox_update(app, action);
    }
    if app.notes.pane.is_some() || app.notes.draft.is_some() {
        return crate::annotation_state::update(app, action).unwrap_or(Outcome::Idle);
    }
    // Opening a menu works from any state that can have one, and the menu
    // owns everything while it is up — it is the last thing opened, so it is
    // the first thing that answers. Both checks come before the toggles
    // below, because `H` reaching the hints THROUGH an open menu would be a
    // key acting on something the reader cannot see.
    if let Action::MenuOpen { at, byte } = action {
        // `popup_setpos`: put the reader's own cursors where the pointer is
        // BEFORE the menu opens, so `Copy code block` copies the block under
        // the pointer and the status bar already names the link the menu is
        // about. Neovim moves the text cursor for exactly this reason. And
        // before the rows are chosen, so `Next code block` is offered by
        // whether there is one after THIS block.
        // A byte the document does not have — any byte of an empty one —
        // names nothing under the pointer, and asked for a block that is
        // not there. The terminal never sends one (its hit-test finds no
        // span); a frontend that builds actions itself could.
        let byte = byte.filter(|&b| (b as usize) < app.doc.text.len() && app.doc.block_count() > 0);
        if let Some(b) = byte {
            app.aim_at(b);
        }
        let items = match byte {
            Some(b) => crate::menu::context(app, b),
            None => crate::menu::global(app),
        };
        app.menu = Some(crate::menu::Menu::new(items, at));
        return Outcome::Redraw;
    }
    if app.menu.is_some() {
        return menu_update(app, action);
    }
    // The theme is the event loop's to change — see `App::theme_cycle`. It
    // is routed here rather than intercepted before `update` so that a menu
    // row, a footer button and `T` all travel the same path.
    if let Action::ThemeCycle = action {
        app.theme_cycle = true;
        return Outcome::Redraw;
    }
    // The lamp switch works from ANY state — hiding the hints must never
    // require first backing out of whatever you were doing.
    if let Action::HintsToggle = action {
        app.hints = !app.hints;
        app.keep_setting(|dir, a| crate::config::save_hints_in(dir, a.hints));
        app.relayout(); // the reader's text height changes with the row
        return Outcome::Redraw;
    }
    if let Action::MeasureStep(d) = action {
        step_measure(app, d);
        return Outcome::Redraw;
    }
    if let Some(out) = settings_action(app, action) {
        return out;
    }
    if let Action::BreadcrumbToggle = action {
        app.breadcrumb = !app.breadcrumb;
        app.keep_setting(|dir, a| crate::config::save_breadcrumb_in(dir, a.breadcrumb));
        app.relayout(); // the band's rows come from / return to the text
        return Outcome::Redraw;
    }
    // The capital toggles. `I` is a pane (`refuses` has had its say); `S`
    // and `A` work from any reader state, as `H` and `B` do.
    if !app.is_home() {
        match action {
            Action::InfoToggle => {
                app.info = !app.info;
                app.info_scroll = 0;
                app.info_links = app.info.then(|| LinkCounts::of(app));
                return Outcome::Redraw;
            }
            Action::FocusToggle => {
                app.focus = !app.focus;
                return Outcome::Redraw;
            }
            Action::AutoToggle => return auto_read_toggle(app),
            _ => {}
        }
    }
    // The help overlay owns the keyboard while it is up: typing narrows the
    // sheet, arrows scroll it, dismiss-shaped actions close it, everything
    // else is inert — a stray keystroke must not navigate the document
    // underneath.
    if app.help.is_some() {
        return help_update(app, action);
    }
    // The outline picker owns the keyboard the same way (help wins when
    // both would apply — it is bound in outline mode's key set as nothing,
    // so the case cannot arise from keys, only from synthetic actions).
    if app.outline.is_some() {
        return outline_update(app, action);
    }
    if let Some(outcome) = scroll_info(app, action) {
        return outcome;
    }
    if app.is_home() {
        return home_update(app, action);
    }
    reader_update(app, action)
}

/// The release of a click that already acted: no press pending, nothing
/// selected. See the comment where `update` asks.
fn stale_release(app: &App, action: Action) -> bool {
    action == Action::SelectRelease && app.sel_anchor.is_none() && app.selection.is_none()
}

/// One modal thing at a time: is `action` an opener the open pane refuses?
///
/// While a pane is up, a plain opener of another pane ([`Pane::switches`])
/// REPLACES it — the open pane closes, as its own Esc would close it, and
/// the new one opens — so nothing is ever drawn over the pane that holds
/// the keys, nor left open under another one. That is what the `≡`
/// launcher does over any pane, and what a pane-opening key does over a
/// pane that takes no typing (`key_action` decides which keys get that
/// far: a pane with a text field keeps its letters as text). A pane's own
/// opener is its closer and goes through untouched.
///
/// Refused instead, silently as before: an opener that also ACTS on the
/// page — following a link, opening an image, starting a note at a place,
/// peeking a footnote — since what it would act on is hidden under the
/// pane; and anything at all over a note being written
/// ([`App::pane_closer`] is `None` for it), because replacing the draft
/// would throw it away.
fn refuses(app: &mut App, action: Action) -> bool {
    let Some(open) = app.pane() else {
        return false;
    };
    if !Pane::opened_by(action).is_some_and(|wants| wants != Opens::Pane(open)) {
        return false;
    }
    match app.pane_closer() {
        Some(close) if Pane::switches(action) => {
            update(app, close);
            // A closer that left something up (a filter cleared, not a
            // pane closed) must not let a second pane join it.
            app.pane().is_some()
        }
        _ => true,
    }
}

/// A click beside the open pane: close it, and that is all it does —
/// answered before the small-window gate too, whose own closer is this one.
fn close_beside(app: &mut App, action: Action) -> Option<Outcome> {
    (action == Action::PaneClose).then(|| {
        app.pane_closer()
            .map_or(Outcome::Idle, |close| update(app, close))
    })
}

fn blocked_action(app: &mut App, action: Action) -> Option<Outcome> {
    if let Some((_, close)) = app.blocked_pane() {
        if action == Action::Quit {
            return Some(Outcome::Quit);
        }
        if action != close {
            if matches!(
                action,
                Action::Dismiss
                    | Action::CloseFile
                    | Action::Back
                    // What the notes list's own Esc, `q` and `V` send.
                    | Action::NotesToggle
                    | Action::NoteInput(crate::action::NoteKey::Cancel)
                    | Action::OutlineKey(SearchKey::Cancel)
                    | Action::HelpKey(SearchKey::Cancel)
                    | Action::HomeKey(SearchKey::Cancel)
            ) {
                return Some(update(app, close));
            }
            return Some(Outcome::Idle);
        }
    }
    None
}

fn scroll_info(app: &mut App, action: Action) -> Option<Outcome> {
    if app.pane() != Some(Pane::Info)
        || !matches!(
            action,
            Action::Scroll(..) | Action::GoToStart | Action::GoToEnd
        )
    {
        return None;
    }
    let height = usize::from(app.info_size().1.saturating_sub(2));
    let max = app.info_lines().len().saturating_sub(height);
    let current = app.info_scroll.min(max);
    app.info_scroll = match action {
        // The ends move the CARD, never the document under it.
        Action::GoToEnd => max,
        Action::Scroll(span, delta) => {
            let rows = delta.unsigned_abs() as usize
                * match span {
                    Span::Line => 1,
                    Span::HalfPage => (height / 2).max(1),
                    Span::Page => height.max(1),
                };
            if delta < 0 {
                current.saturating_sub(rows)
            } else {
                current.saturating_add(rows).min(max)
            }
        }
        _ => 0, // GoToStart
    };
    Some(Outcome::Redraw)
}

fn lightbox_update(app: &mut App, action: Action) -> Outcome {
    match action {
        Action::Dismiss | Action::CloseFile | Action::Back => {
            app.lightbox = None;
            Outcome::Redraw
        }
        Action::ImageStep(delta) => {
            let blocks = crate::images::image_blocks(&app.doc);
            let index = blocks
                .iter()
                .position(|b| Some(*b) == app.lightbox)
                .unwrap_or(0);
            if !blocks.is_empty() {
                let next = (i64::try_from(index).unwrap_or(0) + i64::from(delta))
                    .rem_euclid(i64::try_from(blocks.len()).unwrap_or(1));
                app.lightbox = Some(blocks[usize::try_from(next).unwrap_or(0)]);
            }
            Outcome::Redraw
        }
        // `Enter` in the lightbox arrives as `ImageAllow` only over a refused
        // image (`main.rs::key_action`); a click on `[show]` the same. The
        // ONLY place consent is given: the lightbox is what names the path.
        Action::ImageAllow(block, plan) => allow_image(app, block, plan),
        Action::Quit => Outcome::Quit,
        _ => Outcome::Idle,
    }
}

/// The reader chose to see an image the folder rule refused: remember its
/// canonical path for this session, and let `Images::sync` replan.
///
/// Only the block the lightbox is showing, which names its path, and only
/// under the plan the question was asked in (`App::image_plan`): a reload
/// closes the lightbox and replans, so an answer carried over from a frame
/// painted for the old parse — a block index that now names another file —
/// is refused, as is a hand-built action with no question on screen. The
/// path consented to is the canonical one the refusal recorded.
fn allow_image(app: &mut App, block: BlockIdx, plan: u32) -> Outcome {
    if app.lightbox != Some(block) || plan != app.image_plan {
        return Outcome::Idle;
    }
    let Some(path) = app.image_outside.get(&block).cloned() else {
        return Outcome::Idle;
    };
    let name = crate::plain::shown(&path);
    app.note = Some(format!("showing {name} for this session"));
    app.image_consent.insert(path);
    Outcome::Redraw
}

/// Open images without moving the underlying document or its selection.
fn open_image(app: &mut App, requested: Option<BlockIdx>) -> Outcome {
    let blocks = crate::images::image_blocks(&app.doc);
    let current = app.layout.block_at_row(app.view.scroll_row);
    let block = requested.filter(|b| blocks.contains(b)).or_else(|| {
        requested
            .is_none()
            .then(|| {
                blocks
                    .iter()
                    .find(|b| b.0 >= current.0)
                    .or_else(|| blocks.first())
                    .copied()
            })
            .flatten()
    });
    if let Some(block) = block {
        app.lightbox = Some(block);
        app.auto_read = false;
        app.following = false;
        Outcome::Redraw
    } else {
        app.note = Some("No image here".into());
        Outcome::Redraw
    }
}

/// Transitions while the help sheet is up.
///
/// Typing narrows, arrows scroll, dismiss-shaped actions close, and nothing
/// else reaches the document — the sheet is modal in exactly the way a menu
/// is, and for the same reason: a keystroke acting on something the reader
/// cannot see is worse than one doing nothing.
fn help_update(app: &mut App, action: Action) -> Outcome {
    match action {
        // A click on a row: the sheet closes and the row's key is pressed.
        // The table carries what that key does (`keymap::HelpRow`), held to
        // the real dispatcher by a test, so what runs is what the key beside
        // the description would have run.
        Action::HelpRun(i) => {
            let table = if app.is_home() {
                crate::keymap::HOME_HELP
            } else {
                crate::keymap::READER_HELP
            };
            let Some(run) = table.get(i as usize).and_then(|&(_, _, run)| run) else {
                return Outcome::Idle; // a sentence, not a key
            };
            app.help = None;
            // The sheet's own key would only reopen it.
            if run == Action::HelpToggle {
                return Outcome::Redraw;
            }
            // What the key would have done, outcome included: `q` and `Q`
            // were the two rows that lit up and did nothing, because the
            // answer "quit" was thrown away here.
            match update(app, run) {
                Outcome::Quit => Outcome::Quit,
                _ => Outcome::Redraw,
            }
        }
        Action::HelpToggle | Action::Dismiss | Action::CloseFile => {
            app.help = None;
            Outcome::Redraw
        }
        Action::HelpKey(k) => match k {
            SearchKey::Char(c) => {
                if let Some(h) = app.help.as_mut() {
                    h.filter.push(c);
                    h.scroll = 0;
                }
                Outcome::Redraw
            }
            SearchKey::Backspace | SearchKey::DeleteWord | SearchKey::Clear => {
                if let Some(h) = app.help.as_mut() {
                    erase_input(&mut h.filter, k, false);
                }
                Outcome::Redraw
            }
            SearchKey::Accept | SearchKey::Recall(_) => Outcome::Idle,
            // Two-stage escape, the filter's shape: clear the filter first,
            // close the sheet only when there is nothing left to clear.
            SearchKey::Cancel => {
                let empty = app.help.as_ref().is_some_and(|h| h.filter.is_empty());
                if empty {
                    app.help = None;
                } else if let Some(h) = app.help.as_mut() {
                    h.filter.clear();
                }
                Outcome::Redraw
            }
        },
        Action::Scroll(_, n) => {
            if let Some(h) = app.help.as_mut() {
                let step = u16::try_from(n.unsigned_abs()).unwrap_or(u16::MAX);
                h.scroll = if n < 0 {
                    h.scroll.saturating_sub(step)
                } else {
                    h.scroll.saturating_add(step)
                };
            }
            Outcome::Redraw
        }
        Action::GoToStart => {
            app.auto_read = false;
            if let Some(h) = app.help.as_mut() {
                h.scroll = 0;
            }
            Outcome::Redraw
        }
        Action::Quit => Outcome::Quit,
        _ => Outcome::Idle,
    }
}

/// Transitions while a menu is up.
///
/// Four keys and the pointer, and nothing else reaches the document — a
/// menu is modal in exactly the way the help sheet is. Choosing runs the
/// item's own action through `update` again, so a menu adds no behaviour of
/// its own: every row is a thing carrel could already do.
fn menu_update(app: &mut App, action: Action) -> Outcome {
    match action {
        Action::MenuMove(n) => {
            let rows = app.menu_rows();
            if let Some(m) = app.menu.as_mut() {
                m.step(n);
                m.top = m.first(app.cols, rows);
            }
            Outcome::Redraw
        }
        // Hover fires on every pointer motion, so an unchanged selection
        // must report `Idle` — otherwise moving the mouse across a menu
        // repaints the whole screen once per cell.
        Action::MenuHover(i) => {
            let rows = app.menu_rows();
            let Some(m) = app.menu.as_mut() else {
                return Outcome::Idle;
            };
            m.top = m.first(app.cols, rows);
            let before = m.selected;
            m.hover(i as usize);
            if m.selected == before {
                Outcome::Idle
            } else {
                Outcome::Redraw
            }
        }
        Action::MenuClose => {
            app.menu = None;
            Outcome::Redraw
        }
        Action::MenuPick(i) => {
            let Some(chosen) = app.menu.as_ref().and_then(|m| m.item(i as usize)) else {
                // A gap, a greyed row, or an index from a frame that no
                // longer describes this menu: absorbed, never guessed at.
                return Outcome::Idle;
            };
            app.menu = None;
            update(app, chosen)
        }
        Action::MenuChoose => {
            let Some(chosen) = app.menu.as_ref().and_then(crate::menu::Menu::chosen) else {
                return Outcome::Idle;
            };
            app.menu = None;
            update(app, chosen)
        }
        // Ctrl-C still leaves, from here as from everywhere.
        Action::Quit => Outcome::Quit,
        _ => Outcome::Idle,
    }
}

/// Transitions while the outline picker is up.
fn outline_update(app: &mut App, action: Action) -> Outcome {
    match action {
        Action::OutlineToggle => {
            app.outline = None;
            Outcome::Redraw
        }
        Action::OutlineMove(n) => {
            let last = app.outline_matches().len().saturating_sub(1);
            if let Some(o) = app.outline.as_mut() {
                o.selected = if n < 0 {
                    o.selected.saturating_sub(n.unsigned_abs() as usize)
                } else {
                    o.selected.saturating_add(n.unsigned_abs() as usize)
                }
                .min(last);
            }
            Outcome::Redraw
        }
        Action::OutlineKey(k) => {
            match k {
                SearchKey::Recall(_) => return Outcome::Idle,
                SearchKey::Char(c) => {
                    if let Some(o) = app.outline.as_mut() {
                        o.filter.push(c);
                    }
                }
                SearchKey::Backspace | SearchKey::DeleteWord | SearchKey::Clear => {
                    if let Some(o) = app.outline.as_mut() {
                        erase_input(&mut o.filter, k, false);
                    }
                }
                SearchKey::Accept => return outline_update(app, Action::OutlineJump),
                // Two-stage escape, exactly like the home filter.
                SearchKey::Cancel => {
                    let empty = app.outline.as_ref().is_none_or(|o| o.filter.is_empty());
                    if empty {
                        app.outline = None;
                    } else if let Some(o) = app.outline.as_mut() {
                        o.filter.clear();
                    }
                    return Outcome::Redraw;
                }
            }
            // The list shrank or grew: keep the selection on it.
            let last = app.outline_matches().len().saturating_sub(1);
            if let Some(o) = app.outline.as_mut() {
                o.selected = o.selected.min(last);
            }
            Outcome::Redraw
        }
        // The picker owns the keyboard while it is up, and `update` routes
        // every action here — so the click's action belongs here too, beside
        // the jump it delegates to, not in `reader_update` where it can never
        // arrive.
        Action::OutlineJumpAt(i) => {
            let i = i as usize;
            if i >= app.outline_matches().len() {
                return Outcome::Idle;
            }
            let Some(o) = app.outline.as_mut() else {
                return Outcome::Idle;
            };
            o.selected = i;
            outline_update(app, Action::OutlineJump)
        }
        Action::OutlineJump => {
            let matches = app.outline_matches();
            let Some(block) = app
                .outline
                .as_ref()
                .and_then(|o| matches.get(o.selected).copied())
            else {
                return Outcome::Idle;
            };
            app.outline = None;
            app.following = false;
            app.auto_read = false;
            // A jump is a link follow in spirit: Ctrl-O comes back.
            app.push_here();
            let byte = app.doc.node_for_block(block).doc.start;
            let h = app.text_h();
            app.reveal_byte(byte, h, Where::Top);
            Outcome::Redraw
        }
        Action::Quit => Outcome::Quit,
        _ => Outcome::Idle,
    }
}

/// Every home action, then one scroll clamp.
///
/// The clamp lives here rather than in the arms because an arm that forgot it
/// would leave the selection off screen with nothing to point at — and there
/// are a dozen arms that move a selection.
fn home_update(app: &mut App, action: Action) -> Outcome {
    let resume = app.home().map_or(0, crate::home::Home::resume_shown);
    let (_, list_h) = crate::home::list_geometry(app.cols, app.rows, app.hints, resume);
    let (cols, rows) = (app.cols, app.rows);
    let out = home_action(app, action);
    let pane_rows = if app.rows == rows {
        app.pane_rows()
    } else {
        rows
    };
    if let Some(h) = app.home_mut() {
        h.clamp_scroll(usize::from(list_h));
        h.clamp_picker_scroll(cols, pane_rows);
    }
    out
}

#[allow(clippy::too_many_lines)]
fn home_action(app: &mut App, action: Action) -> Outcome {
    match action {
        Action::Quit => return Outcome::Quit,

        Action::HomeOpen => {
            // In content-search mode Enter opens the selected HIT, with the
            // query as the live in-document search, landed on match one.
            let search_query = app.home().and_then(|h| {
                (h.mode == HomeMode::Search).then(|| {
                    (
                        h.hits.get(h.hit_selected).map(|hit| hit.path.clone()),
                        h.query.clone(),
                    )
                })
            });
            if let Some((hit_path, query)) = search_query {
                let Some(path) = hit_path else {
                    return Outcome::Idle;
                };
                return match app.open_path(&path) {
                    Ok(()) => {
                        app.matches = Some(search(&app.doc, &query, true));
                        return update(app, Action::MatchStep(1));
                    }
                    Err(e) => {
                        if let Some(h) = app.home_mut() {
                            h.note = Some(cannot_open_note(&h.root, &path, &e));
                        }
                        Outcome::Redraw
                    }
                };
            }
            let Some(path) = app
                .home()
                .and_then(|h| h.selected_path().map(Path::to_path_buf))
            else {
                return Outcome::Idle;
            };
            return match app.open_path(&path) {
                Ok(()) => Outcome::Redraw,
                // Staying on the home screen with a note beats dropping the
                // user into an empty reader wondering what happened.
                Err(e) => {
                    if let Some(h) = app.home_mut() {
                        h.note = Some(cannot_open_note(&h.root, &path, &e));
                    }
                    Outcome::Redraw
                }
            };
        }

        // `Tab` in content search: read the hits as a document rather than
        // opening one file. Like `HomeOpen` this does no I/O of its own —
        // the hits are already in memory — so the no-I/O rule still holds.
        Action::HomeOpenResults => {
            let Some((root, query, hits)) = app.home().and_then(|h| {
                (h.mode == HomeMode::Search)
                    .then(|| (h.root.clone(), h.query.clone(), h.hits.clone()))
            }) else {
                return Outcome::Idle;
            };
            if hits.is_empty() {
                if let Some(h) = app.home_mut() {
                    h.note = Some("no results — type to search".into());
                }
                return Outcome::Redraw;
            }
            let capped = app.home().is_some_and(|h| h.grep_capped);
            app.open_results(&root, &query, &hits, capped);
            return Outcome::Redraw;
        }

        // A click in the picker. Clamped, so an index from a frame that has
        // since changed can never point past the last match.
        Action::PickerSelect(i) => {
            if let Some(h) = app.home_mut() {
                h.picker.selected = i.min(h.picker.roots.len().saturating_sub(1));
            }
            return Outcome::Redraw;
        }
        // Walking the path row. Deliberately NOT persisted: `d` is how a
        // directory becomes your default and a remembered place, and
        // clicking through a few folders to find something is not that. The
        // walk restarts because `run_home` compares `home.root` to the root
        // it is scanning, so changing it here is the whole transition.
        Action::HomeUp => {
            let Some(up) = app.home().and_then(crate::home::Home::parent) else {
                if let Some(h) = app.home_mut() {
                    h.note = Some("already at the top folder".into());
                }
                return Outcome::Redraw;
            };
            return go_to_root(app, up);
        }
        Action::HomeCrumb(i) => {
            let Some(target) = app
                .home()
                .map(|h| crate::home::crumbs(&h.root))
                .and_then(|c| c.get(i).map(|c| c.path.clone()))
            else {
                return Outcome::Idle;
            };
            // Clicking the segment you are already in is a no-op rather than
            // a rescan that scrolls the list back to the top.
            if app.home().is_some_and(|h| h.root == target) {
                return Outcome::Idle;
            }
            return go_to_root(app, target);
        }

        Action::PickerChoose => {
            // Enter follows the HIGHLIGHT, and falls back to the typed path
            // only when nothing matched it — so a path typed in full still
            // works even where its parent cannot be listed.
            let Some(root) = app.home().and_then(|h| {
                let p = &h.picker;
                p.roots.get(p.selected).cloned().or_else(|| {
                    Some(p.typed.trim())
                        .filter(|t| !t.is_empty())
                        .map(crate::home::expand_typed)
                })
            }) else {
                return Outcome::Idle;
            };
            let root = rooted(&root, std::env::current_dir().ok().as_deref());
            if !root.is_dir() {
                if let Some(h) = app.home_mut() {
                    h.note = Some(format!("not a folder: {}", root.display()));
                }
                return Outcome::Redraw;
            }
            // Persisting here is the whole point of the picker: it is how a
            // choice becomes the default — and a place. A failed write is not
            // worth blocking the user over — the choice still applies to this
            // run. Tests run with no `config_dir`, so they can never write the
            // real file.
            let saved = match app.config_dir.as_deref() {
                Some(dir) => crate::config::save_root_in(dir, &root)
                    .and_then(|()| crate::config::add_place_in(dir, &root)),
                None => Ok(()),
            };
            if let Some(h) = app.home_mut() {
                // The menu reflects the new favourite immediately.
                h.places.retain(|p| p != &root);
                h.places.insert(0, root.clone());
                h.places.truncate(crate::config::PLACE_CAP);
            }
            let cached = crate::scan::load_cache(&root);
            if let Some(h) = app.home_mut() {
                h.set_root(root, cached);
                if let Err(e) = saved {
                    h.note = Some(format!("could not remember that folder: {e}"));
                }
            }
            return Outcome::Redraw;
        }

        Action::HomeResume(i) => {
            let Some(path) = app
                .home()
                .and_then(|h| h.resume.get(i))
                .map(|r| r.path.clone())
            else {
                return Outcome::Idle;
            };
            return match app.open_path(&path) {
                Ok(()) => Outcome::Redraw,
                Err(e) => {
                    if let Some(h) = app.home_mut() {
                        h.note = Some(cannot_open_note(&h.root, &path, &e));
                    }
                    Outcome::Redraw
                }
            };
        }

        Action::HelpToggle => {
            app.help = Some(Help::default());
            return Outcome::Redraw;
        }

        Action::PickerOpen => {
            // The library browser opens ON a directory: the one `carrel` was
            // run from when it is still there (maintainer report, 2026-09-01
            // — with a saved root on file, `d` offered the last directory
            // read in rather than the one just `cd`-ed to), else the screen's
            // own root. Either way the dialog lists the neighbourhood —
            // parent, itself, children, remembered places — so it is
            // browsable before a single keystroke, and the highlight is
            // already on "here" before one.
            let start = app
                .launch_dir
                .clone()
                .filter(|d| d.is_dir())
                .or_else(|| app.home().map(|h| h.root.clone()));
            if let Some(h) = app.home_mut() {
                if let Some(start) = start {
                    h.picker.browsing = start;
                } else {
                    h.picker.browsing = h.root.clone();
                }
                h.picker.typed.clear();
                h.picker.selected = 0;
                h.picker.top = 0;
                h.relist_picker();
                h.mode = HomeMode::Picker;
            }
            return Outcome::Redraw;
        }

        _ => {}
    }

    // Captured before the borrow: `HomePage` needs the list's own height,
    // and once `h` is held `app` is gone.
    let page_rows = {
        let resume = app.home().map_or(0, crate::home::Home::resume_shown);
        crate::home::list_geometry(app.cols, app.rows, app.hints, resume)
            .1
            .max(1)
    };
    let Some(h) = app.home_mut() else {
        return Outcome::Idle;
    };

    match action {
        Action::HomeSort => {
            h.cycle_sort();
            h.note = Some(format!("sorted {}", h.sort.label()));
            let sort = h.sort;
            app.keep_setting(|dir, _| crate::config::save_sort_in(dir, sort.name()));
            Outcome::Redraw
        }
        Action::HomeSearchMode => {
            h.mode = HomeMode::Search;
            h.query.clear();
            h.hits.clear();
            h.hit_selected = 0;
            h.grep_done = false;
            h.grep_capped = false;
            Outcome::Redraw
        }
        // A click. `Home::select` clamps and routes by mode, so an index from
        // a frame that has since changed cannot put the selection out of range.
        Action::HomeSelect(i) => {
            h.select(i);
            Outcome::Redraw
        }
        Action::HomeMove(n) if h.mode == HomeMode::Search => {
            let last = h.hits.len().saturating_sub(1);
            h.hit_selected = if n < 0 {
                h.hit_selected.saturating_sub(n.unsigned_abs() as usize)
            } else {
                h.hit_selected.saturating_add(n.unsigned_abs() as usize)
            }
            .min(last);
            Outcome::Redraw
        }
        Action::HomeKey(k) if h.mode == HomeMode::Search => {
            // As in the filter: the next edit is the reader moving on from a
            // note, and the query's echo comes back.
            if !matches!(k, SearchKey::Accept | SearchKey::Recall(_)) {
                h.note = None;
            }
            match k {
                SearchKey::Char(c) => {
                    h.query.push(c);
                    h.hits.clear();
                    h.hit_selected = 0;
                    h.grep_done = false;
                    h.grep_capped = false;
                }
                SearchKey::Backspace | SearchKey::DeleteWord | SearchKey::Clear => {
                    erase_input(&mut h.query, k, false);
                    h.hits.clear();
                    h.hit_selected = 0;
                    h.grep_done = false;
                    h.grep_capped = false;
                }
                SearchKey::Accept | SearchKey::Recall(_) => return Outcome::Idle,
                // Two-stage escape, same as the filter.
                SearchKey::Cancel => {
                    if h.query.is_empty() {
                        h.mode = HomeMode::Normal;
                        h.hits.clear();
                    } else {
                        h.query.clear();
                        h.hits.clear();
                        h.hit_selected = 0;
                    }
                }
            }
            Outcome::Redraw
        }
        // A screenful. The page is the list's OWN height, from the same
        // geometry function paint and hit-testing use — keys.rs has no
        // viewport and would have had to guess a constant.
        Action::HomePage(d) => {
            let page = i32::from(page_rows);
            h.move_by(if d < 0 { -page } else { page });
            Outcome::Redraw
        }
        Action::HomeMove(n) => {
            if h.mode == HomeMode::Picker {
                let last = h.picker.roots.len().saturating_sub(1);
                h.picker.selected = if n < 0 {
                    h.picker.selected.saturating_sub(n.unsigned_abs() as usize)
                } else {
                    h.picker
                        .selected
                        .saturating_add(n.unsigned_abs() as usize)
                        .min(last)
                };
            } else {
                h.move_by(n);
            }
            Outcome::Redraw
        }
        Action::HomeGo(Edge::First) => {
            h.go_first();
            Outcome::Redraw
        }
        Action::HomeGo(Edge::Last) => {
            h.go_last();
            Outcome::Redraw
        }
        // Cancelling the picker also lands here: it opens from the menu
        // (`d` is a normal-mode key), so Esc returns to the menu — genuinely
        // the same transition.
        Action::HomeNormalMode | Action::PickerCancel => {
            h.mode = HomeMode::Normal;
            Outcome::Redraw
        }
        Action::HomeFilterMode => {
            h.mode = HomeMode::Filter;
            Outcome::Redraw
        }
        // In the picker, keystrokes belong to the picker alone — NOTHING may
        // fall through to the filter hidden behind the overlay, a corruption
        // that used to stay invisible until Esc. Typing filters the rows and
        // re-lists them; a filter with a `/` in it completes a path instead.
        Action::HomeKey(k) if h.mode == HomeMode::Picker => {
            match k {
                SearchKey::Char(c) => h.picker.typed.push(c),
                // Ctrl-W and Ctrl-U edit text and never navigate: on an
                // empty input there is nothing to edit, so nothing happens —
                // not the climb Backspace makes there, and not a relist that
                // would move the highlight.
                SearchKey::DeleteWord | SearchKey::Clear => {
                    if h.picker.typed.is_empty() {
                        return Outcome::Idle;
                    }
                    erase_input(&mut h.picker.typed, k, true);
                }
                SearchKey::Backspace => {
                    if h.picker.typed.is_empty() {
                        // Nothing to erase: climb instead, the keyboard twin
                        // of the `..` row. The mouse has that row; the
                        // keyboard has this and `←`.
                        if !h.picker_up() {
                            h.note = Some("already at the top folder".into());
                        }
                        return Outcome::Redraw;
                    }
                    backspace_grapheme(&mut h.picker.typed);
                }
                SearchKey::Accept | SearchKey::Recall(_) => return Outcome::Idle,
                // Two-stage escape, the same shape as the filter's: clear the
                // filter first, close the picker only when there is nothing
                // left to clear.
                SearchKey::Cancel => {
                    if h.picker.typed.is_empty() {
                        h.mode = HomeMode::Normal;
                        return Outcome::Redraw;
                    }
                    h.picker.typed.clear();
                }
            }
            h.relist_picker();
            Outcome::Redraw
        }
        // Browse without choosing: into the highlight, or up one level. The
        // dialog stays up either way; only Enter commits to a new root.
        Action::PickerDescend => {
            if h.mode != HomeMode::Picker || !h.picker_descend() {
                return Outcome::Idle;
            }
            Outcome::Redraw
        }
        Action::PickerUp => {
            if h.mode != HomeMode::Picker || !h.picker_up() {
                return Outcome::Idle;
            }
            Outcome::Redraw
        }
        Action::HomeKey(k) => {
            // An edit is the reader moving on: a note the filter row was
            // showing in its place (`cannot open …`) gives the row back.
            if !matches!(k, SearchKey::Accept | SearchKey::Recall(_)) {
                h.note = None;
            }
            match k {
                SearchKey::Char(c) => {
                    h.filter.push(c);
                    h.refilter();
                }
                SearchKey::Backspace | SearchKey::DeleteWord | SearchKey::Clear => {
                    erase_input(&mut h.filter, k, false);
                    h.refilter();
                }
                SearchKey::Accept | SearchKey::Recall(_) => return Outcome::Idle,
                SearchKey::Cancel => {
                    // Two-stage escape: clear the filter first, change mode only
                    // when there is nothing left to clear.
                    if h.filter.is_empty() {
                        h.mode = HomeMode::Normal;
                    } else {
                        h.filter.clear();
                        h.refilter();
                    }
                }
            }
            Outcome::Redraw
        }
        // Reader-only actions cannot corrupt home state.
        _ => Outcome::Idle,
    }
}

#[allow(clippy::too_many_lines)]
fn reader_update(app: &mut App, action: Action) -> Outcome {
    if let Some(outcome) = crate::annotation_state::update(app, action) {
        return outcome;
    }
    let h = app.text_h();
    // Explicit navigation or selection gives the viewport back to the
    // reader. Downward scrolling and GoToEnd keep their follow semantics;
    // layout/resize restoration never passes through this intent guard.
    if matches!(
        action,
        Action::GoToStart
            | Action::GoToRow(_)
            | Action::ScrollTo(_)
            | Action::BlockStep(_)
            | Action::Recenter(_)
            | Action::SearchOpen(_)
            | Action::MatchStep(_)
            | Action::LinkStep(_)
            | Action::CrumbJump(_)
            | Action::OutlineJumpTo(_)
            | Action::MarkNext
            | Action::MarkListJump
            | Action::FootnoteJump
            | Action::FootnoteJumpAt(_)
            | Action::CodeStep(_)
            | Action::ChangeStep(_)
            | Action::TaskOpen
            | Action::TaskStep(_)
            | Action::SelectAnchor(_)
            | Action::SelectWord(_)
            | Action::SelectBlock(_)
    ) {
        app.following = false;
        app.auto_read = false;
    }
    // Notes are one-shot: whatever happens next replaces or clears them.
    app.note = None;
    match action {
        Action::Quit => {
            app.save_position();
            Outcome::Quit
        }

        Action::CloseFile => close_file(app),

        // The `⌂`. With a home screen behind this document it is exactly
        // what `q` does; without one — a document opened directly, or piped
        // in — `q` quits, and this does not. A reader who clicked an icon
        // labelled "the file list" and got an exited program would be right
        // to be annoyed.
        Action::GoHome => {
            if app.home_stash.is_some() {
                return close_file(app);
            }
            app.save_position();
            // `Path::new("doc.md").parent()` is `Some("")`, not `None` — the
            // same trap `library_root` documents. An empty parent means the
            // working directory, and `open_home` makes that absolute.
            let dir = app.doc_dir();
            app.goto_home = Some(if dir.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                dir
            });
            Outcome::Redraw
        }

        Action::ScrollTo(row) => {
            app.view.scroll_to(&app.doc, &app.layout, row, h);
            Outcome::Redraw
        }

        Action::FoldToggle => {
            let Some(target) = app.fold_target() else {
                app.note = Some("no section here to collapse".into());
                return Outcome::Redraw;
            };
            match target {
                FoldTarget::Section(id) => {
                    if !app.folded.remove(&id) {
                        app.folded.insert(id);
                    }
                }
                FoldTarget::Details(i) => {
                    if !app.folded_details.remove(&i) {
                        app.folded_details.insert(i);
                    }
                }
            }
            app.after_fold_change();
            Outcome::Redraw
        }
        Action::FoldAll => {
            app.folded = app
                .doc
                .nodes
                .iter()
                .filter(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. }))
                .map(|n| n.id)
                .collect();
            app.folded_details =
                (0..u32::try_from(app.doc.details.len()).unwrap_or(u32::MAX)).collect();
            app.after_fold_change();
            Outcome::Redraw
        }
        Action::UnfoldAll => {
            app.folded.clear();
            app.folded_details.clear();
            app.after_fold_change();
            Outcome::Redraw
        }

        Action::Dismiss => {
            app.selected_link = None;
            app.selection = None;
            app.sel_anchor = None;
            // …and the highlights an ACCEPTED search left behind. Cancelling
            // mid-typing goes through `SearchKey::Cancel`, which also restores
            // the pre-search position; this does not, and must not — accepting
            // a search moved the reader somewhere on purpose, so clearing the
            // highlights afterwards is not an undo.
            app.matches = None;
            // And the two things the status row was offering: they were
            // news, and Esc is how news is put away.
            app.changed.clear();
            app.change_base = None;
            app.sibling = None;
            Outcome::Redraw
        }

        Action::SelectAnchor(cluster) => {
            app.selection = None;
            app.sel_anchor = Some(cluster);
            Outcome::Redraw
        }
        Action::SelectDrag(cluster) => {
            let Some(anchor) = app.sel_anchor else {
                return Outcome::Idle;
            };
            let start = anchor.0.min(cluster.0);
            let end = anchor.1.max(cluster.1);
            // A drag that has covered nothing yet — a jitter along a gap row,
            // whose inverted anchor meets itself — selects nothing; an empty
            // `Some` offered `Copy selection` rows that copied nothing.
            app.selection = (start < end).then_some(start..end);
            Outcome::Redraw
        }
        // Drag autoscroll: the pointer is held above or below the text, so
        // scroll a step toward it and extend the selection to whatever the
        // edge row now shows — exactly what the next motion report would do
        // if the hand moved. A plain scroll, so folds never change and the
        // document ends stop it.
        Action::DragScroll((col, row)) => {
            if app.sel_anchor.is_none() || app.pane().is_some() {
                return Outcome::Idle;
            }
            let edge = app.drag_edge(row);
            if edge == 0 {
                return Outcome::Idle;
            }
            let step = edge.unsigned_abs().min(DRAG_SCROLL_MAX);
            let step = i32::try_from(step).unwrap_or(1) * edge.signum();
            let before = app.view.scroll_row;
            app.view.scroll_by(&app.doc, &app.layout, step, h);
            if app.view.scroll_row == before {
                return Outcome::Idle;
            }
            // Scrolling up off a growing pipe's end is a move away from it.
            if step < 0 {
                app.following = false;
            }
            match app.doc_drag_at(col, row) {
                Some(at) => reader_update(app, Action::SelectDrag(at)),
                None => Outcome::Redraw,
            }
        }
        Action::SelectRelease => {
            let pressed = app.sel_anchor.take();
            // A completed click — press and release with no drag, so no
            // selection formed — on a heading toggles its fold. A fold
            // marker looks clickable; the home list taught us what happens
            // when things look clickable and are not.
            // An inverted anchor is a press on a gap row (`doc_press_at`):
            // a click beside text, not on a heading.
            if app.selection.is_none()
                && let Some((byte, end)) = pressed
                && byte <= end
                && fold_at(app, byte)
            {
                app.click_fold = Some(byte);
                return Outcome::Redraw;
            }
            copy_selection(app);
            Outcome::Redraw
        }
        // The marker itself, which paints two columns left of the text and so
        // was never inside any clickable span. Same resolution as a click on
        // the row: the two must agree, or the glyph and the words beside it
        // would fold different things.
        Action::FoldAt(byte) => {
            if fold_at(app, byte) {
                Outcome::Redraw
            } else {
                Outcome::Idle
            }
        }
        // A breadcrumb segment: jump to that heading through the same gate
        // as the outline jump, with the same history behind it. The id is
        // validated — it indexed the parse the click was painted from, and
        // a reload since may have reused it for a non-heading.
        Action::CrumbJump(id) => {
            let Some(n) = app.doc.nodes.get(id.0 as usize) else {
                return Outcome::Idle;
            };
            if !matches!(n.kind, carrel_core::NodeKind::Heading { .. }) {
                return Outcome::Idle;
            }
            let byte = n.doc.start;
            app.push_here();
            app.reveal_byte(byte, h, Where::Top);
            Outcome::Redraw
        }
        Action::SelectWord(byte) => {
            // The second press of a double-click on a heading: its first
            // press already toggled the fold. Undo that rather than defer
            // every single click by the double-click interval — a beginner
            // clicking a heading should see it fold at once — and take the
            // word the first press was on, which the fold may have moved.
            let byte = match app.click_fold.take() {
                Some(first) => {
                    fold_at(app, first);
                    first
                }
                None => byte,
            };
            app.selection = word_range_at(&app.doc.text, byte);
            Outcome::Redraw
        }
        Action::SelectBlock(byte) => {
            if app.doc.block_count() == 0 {
                return Outcome::Idle;
            }
            let node = app.doc.node_for_block(app.doc.block_at_doc(DocByte(byte)));
            app.selection = (!node.doc.is_empty()).then(|| node.doc.clone());
            Outcome::Redraw
        }

        Action::LinkStep(n) => link_step(app, n, h),

        Action::ImageOpen(block) => open_image(app, block),
        Action::LinkFollow => {
            let block = app.layout.block_at_row(app.view.scroll_row);
            if app.selected_link.is_none()
                && block.get() < app.doc.block_count()
                && matches!(
                    app.doc.node_for_block(block).kind,
                    carrel_core::NodeKind::Image { .. }
                )
            {
                return open_image(app, Some(block));
            }
            app.following = false;
            link_follow(app)
        }
        // The other half of `link_follow`'s external branch: copy a
        // destination instead of opening it, whatever kind it is. Carrel
        // still spawns nothing — this is the row that lets a LOCAL path be
        // pasted somewhere rather than followed.
        Action::LinkCopy => {
            let Some(id) = app.selected_link else {
                return Outcome::Idle;
            };
            let dest = app.doc.links[id.0 as usize].to_string();
            copy_link(app, &dest)
        }
        // A click does in one intent what Tab-then-Enter does in two: the
        // pointer already said which link it meant, so selecting it and
        // following it is one gesture.
        Action::LinkOpen(i) => {
            if app.doc.links.get(i as usize).is_none() {
                return Outcome::Idle;
            }
            app.following = false;
            app.selected_link = Some(LinkId(i));
            link_follow(app)
        }

        Action::Back => go_back(app),
        Action::Forward => go_forward(app),
        Action::BackTo(index) => go_back_to(app, index as usize),

        // A bookmark lands on the block the reader is looking at, not on a
        // raw scroll offset: `zz` and a resize both move the offset, and a
        // mark that drifted off the thing it marked would be useless.
        Action::MarkToggle => {
            if app.doc.block_count() == 0 {
                app.note = Some("nothing here to bookmark".into());
                return Outcome::Redraw;
            }
            let block = app.layout.block_at_row(app.view.scroll_row);
            let at = app.doc.node_for_block(block).doc.start;
            let cleared = if let Some(i) = app.marks.iter().position(|&m| m == at) {
                app.marks.remove(i);
                true
            } else {
                app.marks.push(at);
                app.marks.sort_unstable();
                false
            };
            // The save can change the list — it brings in the bookmarks
            // another carrel set on this document — so the count is taken
            // after it, and so is the open list's cursor, which indexes it.
            let saved = app.save_marks();
            app.mark_list = app
                .mark_list
                .filter(|_| !app.marks.is_empty())
                .map(|i| i.min(app.marks.len() - 1));
            let mut note = if cleared {
                "bookmark cleared".to_string()
            } else {
                let n = app.marks.iter().position(|&m| m == at).unwrap_or(0) + 1;
                format!("bookmark {n} of {}", app.marks.len())
            };
            // It is set, or cleared, for as long as this reader is open;
            // saying only that would be a promise the disk did not keep.
            if let Err(e) = saved {
                use std::fmt::Write as _;
                let _ = write!(note, " — but not saved, so only until you quit: {e}");
            }
            app.note = Some(note);
            Outcome::Redraw
        }

        // The bookmark list: `'` walks blind, `"` shows all. Rows are
        // derived from `marks` at every use — nothing to go stale.
        Action::MarkListToggle => {
            if app.mark_list.is_some() {
                app.mark_list = None;
            } else if app.marks.is_empty() {
                app.note = Some("no bookmarks — press m to set one".into());
                return Outcome::Redraw;
            } else {
                // Land on the first mark at or after the reader, the way the
                // outline picker pre-selects the current section.
                let here = app
                    .doc
                    .node_for_block(app.layout.block_at_row(app.view.scroll_row))
                    .doc
                    .start;
                let sel = app
                    .marks
                    .iter()
                    .position(|&m| m >= here)
                    .unwrap_or(app.marks.len().saturating_sub(1));
                app.mark_list = Some(sel);
            }
            Outcome::Redraw
        }
        Action::MarkListMove(n) => {
            if let Some(sel) = app.mark_list
                && !app.marks.is_empty()
            {
                let last = app.marks.len().saturating_sub(1);
                app.mark_list = Some(if n < 0 {
                    sel.saturating_sub(n.unsigned_abs() as usize)
                } else {
                    sel.saturating_add(n.unsigned_abs() as usize).min(last)
                });
            }
            Outcome::Redraw
        }
        Action::MarkListJump => {
            let Some(&at) = app.mark_list.and_then(|sel| app.marks.get(sel)) else {
                return Outcome::Idle;
            };
            app.mark_list = None;
            app.push_here();
            app.reveal_byte(at, h, crate::action::Where::Top);
            Outcome::Redraw
        }

        Action::MarkNext => {
            if app.marks.is_empty() {
                app.note = Some("no bookmarks — press m to set one".into());
                return Outcome::Redraw;
            }
            let here = app
                .doc
                .node_for_block(app.layout.block_at_row(app.view.scroll_row))
                .doc
                .start;
            // The next one strictly after where we are, wrapping — the only
            // behaviour that lets `'` walk a list of any length.
            let i = app.marks.iter().position(|&m| m > here).unwrap_or(0);
            let at = app.marks[i];
            app.reveal_byte(at, h, Where::Top);
            app.note = Some(format!("bookmark {} of {}", i + 1, app.marks.len()));
            Outcome::Redraw
        }

        // The margin outline's click. Same destination as the outline
        // picker's jump, through the same reveal gate.
        // Backlinks: who points here. Opening starts a query; the event
        // loop streams rows in. Toggling closes it.
        Action::FootnoteJump => footnote_jump(app, h),
        Action::FootnoteJumpAt(byte) => footnote_jump_at(app, byte, h),

        Action::BacklinksToggle => {
            if app.backlinks.is_some() {
                app.backlinks = None;
            } else if app.file.is_none() {
                app.note = Some("a document read from a pipe has no folder to link from".into());
            } else {
                app.backlinks = Some(Backlinks::default());
            }
            Outcome::Redraw
        }
        Action::BacklinksMove(n) => {
            if let Some(b) = app.backlinks.as_mut() {
                let last = b.rows.len().saturating_sub(1);
                b.selected = if n < 0 {
                    b.selected.saturating_sub(n.unsigned_abs() as usize)
                } else {
                    b.selected
                        .saturating_add(n.unsigned_abs() as usize)
                        .min(last)
                };
            }
            Outcome::Redraw
        }
        // A click already said which row; selecting it and opening it is one
        // gesture, and the open itself is the handler that is already tested.
        Action::BacklinksOpenAt(i) => {
            let i = i as usize;
            let Some(b) = app.backlinks.as_mut() else {
                return Outcome::Idle;
            };
            if i >= b.rows.len() {
                return Outcome::Idle;
            }
            b.selected = i;
            update(app, Action::BacklinksOpen)
        }
        Action::ForwardOpenAt(i) => {
            let i = i as usize;
            let Some(f) = app.forward.as_mut() else {
                return Outcome::Idle;
            };
            if i >= f.rows.len() {
                return Outcome::Idle;
            }
            f.selected = i;
            update(app, Action::ForwardOpen)
        }
        Action::MarkListJumpAt(i) => {
            let i = i as usize;
            if app.mark_list.is_none() || i >= app.marks.len() {
                return Outcome::Idle;
            }
            app.mark_list = Some(i);
            update(app, Action::MarkListJump)
        }
        Action::BacklinksOpen => {
            let Some(path) = app
                .backlinks
                .as_ref()
                .and_then(|b| b.rows.get(b.selected))
                .map(|r| r.path.clone())
            else {
                return Outcome::Idle;
            };
            app.backlinks = None;
            let from = app.location();
            match app.open_path(&path) {
                Ok(()) => {
                    if let Some((from, anchor)) = from {
                        app.push_history(from, anchor);
                    }
                    Outcome::Redraw
                }
                Err(e) => {
                    app.note = Some(format!(
                        "cannot open {}: {}",
                        path.display(),
                        open_failure_reason(&e)
                    ));
                    Outcome::Redraw
                }
            }
        }

        // Forward links: who this note points at. Derived whole at open —
        // every destination is already in memory — so there is no query to
        // drive and nothing to stream.
        Action::ForwardToggle => {
            app.forward = if app.forward.is_some() {
                None
            } else {
                Some(Forward {
                    rows: forward_rows(app),
                    selected: 0,
                })
            };
            Outcome::Redraw
        }
        Action::ForwardMove(n) => {
            if let Some(f) = app.forward.as_mut() {
                let last = f.rows.len().saturating_sub(1);
                f.selected = if n < 0 {
                    f.selected.saturating_sub(n.unsigned_abs() as usize)
                } else {
                    f.selected
                        .saturating_add(n.unsigned_abs() as usize)
                        .min(last)
                };
            }
            Outcome::Redraw
        }
        Action::ForwardOpen => {
            let Some(row) = app
                .forward
                .as_ref()
                .and_then(|f| f.rows.get(f.selected))
                .cloned()
            else {
                return Outcome::Idle;
            };
            let Some(path) = row.target else {
                // Not fetchable, and not launched either: copied, exactly as
                // the same destination in the text is.
                let dest = row.dest.clone();
                return copy_link(app, &dest);
            };
            app.forward = None;
            let from = app.location();
            match app.open_path(&path) {
                Ok(()) => {
                    if let Some((from, anchor)) = from {
                        app.push_history(from, anchor);
                    }
                    Outcome::Redraw
                }
                Err(e) => {
                    app.note = Some(format!(
                        "cannot open {}: {}",
                        path.display(),
                        open_failure_reason(&e)
                    ));
                    Outcome::Redraw
                }
            }
        }

        Action::OutlineJumpTo(b) => {
            if b.get() >= app.doc.block_count()
                || !matches!(app.doc.node_for_block(b).kind, NodeKind::Heading { .. })
            {
                return Outcome::Idle;
            }
            app.push_here();
            let byte = app.doc.node_for_block(b).doc.start;
            app.reveal_byte(byte, h, Where::Top);
            Outcome::Redraw
        }

        Action::FollowToggle => {
            if !app.following && !app.can_follow() {
                app.note = Some("nothing is still arriving".into());
                return Outcome::Redraw;
            }
            app.following = !app.following;
            if app.following {
                app.auto_read = false;
                app.view.scroll_to(&app.doc, &app.layout, u32::MAX, h);
                app.note = Some("keeping up with the end".into());
            } else {
                app.note = Some("stopped keeping up".into());
            }
            Outcome::Redraw
        }

        // Stepping the block cursor is a byte-targeted jump like any other,
        // so it goes through `reveal_byte` — a code block inside a fold must
        // unfold its way into view rather than being unreachable.
        Action::CodeStep(n) => {
            let Some(target) = app.next_code_block(n) else {
                app.note = Some("no code block that way".into());
                return Outcome::Redraw;
            };
            app.code_focus = Some(target);
            let byte = app.doc.node_for_block(target).doc.start;
            app.reveal_byte(byte, h, Where::Top);
            Outcome::Redraw
        }

        Action::ChangeStep(n) => {
            if app.changed.is_empty() {
                app.note = Some("nothing has changed since this was opened".into());
                return Outcome::Redraw;
            }
            let top = app.layout.block_at_row(app.view.scroll_row);
            let len = app.changed.len();
            let i = app.step_index(
                StepKind::Change,
                n,
                len,
                app.changed.partition_point(|b| *b <= top),
                app.changed.partition_point(|b| *b < top),
            );
            let at = app.doc.node_for_block(app.changed[i]).doc.start;
            app.reveal_byte(at, h, crate::action::Where::Top);
            app.step_cursor = Some((StepKind::Change, i, app.view.scroll_row));
            app.note = Some(format!("change {} of {len}", i + 1));
            Outcome::Redraw
        }
        Action::SiblingOpen => {
            let Some(sibling) = app.sibling.take() else {
                return Outcome::Idle;
            };
            let from = app.location();
            match app.open_path(&sibling.path) {
                Ok(()) => {
                    if let Some((from, anchor)) = from {
                        app.push_history(from, anchor);
                    }
                }
                Err(e) => {
                    app.note = Some(format!(
                        "cannot open {}: {}",
                        sibling.path.display(),
                        open_failure_reason(&e)
                    ));
                }
            }
            Outcome::Redraw
        }
        Action::TaskOpen => {
            let tasks = app.doc.tasks();
            let open: Vec<u32> = tasks.iter().filter(|t| !t.done).map(|t| t.at).collect();
            if open.is_empty() {
                app.note = Some(match tasks.len() {
                    0 => "no task lists in this document".into(),
                    1 => "the one task here is done".into(),
                    n => format!("all {n} tasks are done"),
                });
                return Outcome::Redraw;
            }
            let here = app
                .doc
                .node_for_block(app.layout.block_at_row(app.view.scroll_row))
                .doc
                .start;
            // The first open task strictly after the top of the view, or
            // round to the first one — counted from the last one visited
            // while the view has not moved, as `c` and `X` count.
            let after = open.partition_point(|&at| at <= here);
            let before = open.partition_point(|&at| at < here);
            let i = app.step_index(StepKind::OpenTask, 1, open.len(), after, before);
            app.reveal_byte(open[i], h, crate::action::Where::Top);
            app.step_cursor = Some((StepKind::OpenTask, i, app.view.scroll_row));
            app.note = Some(format!("open task {} of {}", i + 1, open.len()));
            Outcome::Redraw
        }
        Action::TaskStep(n) => {
            let tasks = app.doc.tasks();
            if tasks.is_empty() {
                app.note = Some("no task lists in this document".into());
                return Outcome::Redraw;
            }
            let here = app
                .doc
                .node_for_block(app.layout.block_at_row(app.view.scroll_row))
                .doc
                .start;
            let len = tasks.len();
            // `partition_point` already yields "the next task after the
            // cursor", so adding the whole step count on top of it landed one
            // too far — in BOTH directions. From the top of a three-task
            // document, five presses of `X` walked 2, 1, 3, 2, 1 instead of
            // 1, 2, 3, 1, 2. `MarkNext` twenty lines up is the model: it takes
            // the first mark strictly after the cursor and adds nothing.
            let i = app.step_index(
                StepKind::Task,
                n,
                len,
                tasks.partition_point(|t| t.at <= here),
                tasks.partition_point(|t| t.at < here),
            );
            let t = &tasks[i];
            app.reveal_byte(t.at, h, crate::action::Where::Top);
            app.step_cursor = Some((StepKind::Task, i, app.view.scroll_row));
            let state = if t.done { "done" } else { "open" };
            app.note = Some(format!("task {} of {len} ({state})", i + 1));
            Outcome::Redraw
        }

        Action::YankBlockAt(b) => {
            if b.get() >= app.doc.block_count()
                || !matches!(app.doc.node_for_block(b).kind, NodeKind::CodeBlock { .. })
            {
                return Outcome::Idle; // a chip from a frame the document outlived
            }
            app.code_focus = Some(b);
            update(app, Action::YankBlock)
        }
        Action::CopyRef(byte) => copy_reference(app, byte),
        Action::CopySection(byte) => copy_section_link(app, byte),
        Action::CopyQuote => copy_quote(app),
        Action::YankBlock => {
            let Some(b) = app.code_focus.or_else(|| app.next_code_block(0)) else {
                app.note = Some("no code block here to copy".into());
                return Outcome::Redraw;
            };
            app.code_focus = Some(b);
            let node = app.doc.node_for_block(b);
            let text = app.doc.text[node.doc.start as usize..node.doc.end as usize].to_string();
            // The same ceiling `copy_selection` applies to a drag, for the
            // same reason: terminals cap OSC 52 string length and truncate or
            // print the tail as literal text, so a 2 MB embedded blob was
            // never going to arrive — and writing it synchronously to the tty
            // from the UI thread made the failure slow as well as silent.
            if text.len() > CLIPBOARD_MAX {
                app.note = Some("code block too large to copy".into());
                return Outcome::Redraw;
            }
            let lines = text.lines().count();
            app.clipboard = Some(Clip::text(&text));
            app.note = Some(format!(
                "copied {lines} line{}",
                if lines == 1 { "" } else { "s" }
            ));
            Outcome::Redraw
        }

        // The heartbeat. Only ever acts while auto-read is on, so a tick
        // that arrives after the reader took over is inert by construction.
        Action::AutoTick => {
            if !app.auto_read {
                return Outcome::Idle;
            }
            // Under a pane the page waits: it scrolled on behind the
            // settings, the info card and a menu, and the reader came back
            // to a place they had not read to.
            if app.pane().is_some() {
                return Outcome::Idle;
            }
            let before = app.view.scroll_row;
            app.view.scroll_by(&app.doc, &app.layout, 1, h);
            if app.view.scroll_row == before {
                app.auto_read = false;
                app.note = Some("the end — auto-read stopped".into());
            }
            Outcome::Redraw
        }

        Action::Scroll(span, n) => {
            // A deliberate move: the reader has the wheel again.
            app.auto_read = false;
            // Scrolling away from the end is a deliberate move: stop following.
            if n < 0 {
                app.following = false;
            }
            let step = match span {
                Span::Line => 1,
                Span::HalfPage => i32::from(h / 2).max(1),
                Span::Page => i32::from(h).max(1),
            };
            app.view
                .scroll_by(&app.doc, &app.layout, n.saturating_mul(step), h);
            Outcome::Redraw
        }

        Action::GoToStart => {
            app.following = false;
            app.view.scroll_to(&app.doc, &app.layout, 0, h);
            Outcome::Redraw
        }
        Action::GoToEnd => {
            app.auto_read = false;
            // `G` on a document that is still being written means "and keep
            // me there" — the one place following turns itself on.
            if app.is_live_pipe() {
                app.following = true;
            }
            app.view.scroll_to(&app.doc, &app.layout, u32::MAX, h);
            Outcome::Redraw
        }
        Action::GoToRow(r) => {
            app.view.scroll_to(&app.doc, &app.layout, r, h);
            Outcome::Redraw
        }

        Action::BlockStep(n) => {
            let cur = app.layout.block_at_row(app.view.scroll_row).0;
            let last = u32::try_from(app.doc.block_count().saturating_sub(1)).unwrap_or(u32::MAX);
            let target = if n < 0 {
                cur.saturating_sub(n.unsigned_abs())
            } else {
                cur.saturating_add(n.unsigned_abs()).min(last)
            };
            let row = app.layout.row_start(BlockIdx(target));
            app.view.scroll_to(&app.doc, &app.layout, row, h);
            Outcome::Redraw
        }

        Action::Recenter(at) => {
            // Positions the CURRENT MATCH, not a cursor — a reader has none.
            let Some(byte) = app
                .matches
                .as_ref()
                .and_then(|m| m.current.and_then(|i| m.ranges.get(i)).map(|r| r.start))
            else {
                return Outcome::Idle;
            };
            app.reveal_byte(byte, h, at);
            Outcome::Redraw
        }

        Action::SearchOpen(dir) => {
            app.search_history.browsing = None;
            app.mode = Mode::Search {
                input: String::new(),
                dir,
                saved: app.view.anchor,
            };
            Outcome::Redraw
        }

        Action::SearchKey(k) => search_key(app, k, h),

        Action::MatchStep(n) => {
            app.following = false;
            let Some(m) = app.matches.as_mut() else {
                return Outcome::Idle;
            };
            if m.ranges.is_empty() {
                return Outcome::Idle;
            }
            let len = m.ranges.len();
            let cur = match m.current {
                Some(i) => {
                    // rem_euclid keeps the step non-negative, so `N` at match 0
                    // wraps to the end rather than underflowing.
                    let span = i32::try_from(len).unwrap_or(i32::MAX);
                    let step = usize::try_from(n.rem_euclid(span)).unwrap_or(0);
                    // Say so when the cycle passes an end — vim's
                    // "search hit BOTTOM", at reader volume.
                    let wrapped = if n >= 0 {
                        step != 0 && i + step >= len
                    } else {
                        let back = usize::try_from((-n).rem_euclid(span)).unwrap_or(0);
                        back != 0 && i < back
                    };
                    if wrapped {
                        app.note = Some(
                            if n >= 0 {
                                "wrapped round to the start"
                            } else {
                                "wrapped round to the end"
                            }
                            .into(),
                        );
                    }
                    (i + step) % len
                }
                // The first step lands ON the first match going forward and the
                // last going backward, rather than stepping past one.
                None => {
                    if n >= 0 {
                        0
                    } else {
                        len - 1
                    }
                }
            };
            m.current = Some(cur);
            let byte = m.ranges[cur].start;
            app.reveal_byte(byte, h, Where::Middle);
            Outcome::Redraw
        }

        Action::HelpToggle => {
            app.help = Some(Help::default());
            Outcome::Redraw
        }

        Action::OutlineToggle => {
            let heads = app.headings();
            if heads.is_empty() {
                app.note = Some("no headings in this document".into());
                return Outcome::Redraw;
            }
            // Pre-select the section being read: the last heading at or
            // before the block on the top row. Not the anchor's block: a gap
            // row's anchor is the separator after the block above it, which
            // `block_at_doc` gives to the next block — a heading, often — so
            // the breadcrumb named one section and the outline the next.
            let at = app.layout.block_at_row(app.view.scroll_row);
            let selected = heads.iter().rposition(|b| *b <= at).unwrap_or(0);
            app.outline = Some(Outline {
                filter: String::new(),
                selected,
            });
            Outcome::Redraw
        }

        Action::RenderedToggle => {
            app.show_rendered = !app.show_rendered;
            // A block a limit kept as source does not change with this key;
            // say so, or pressing it over one looks like a key that broke.
            let kept = app.diagram_refused.len();
            app.note = Some(match (app.show_rendered, kept) {
                (false, _) => "diagrams: as text".to_string(),
                (true, 0) => "diagrams: drawn".to_string(),
                (true, 1) => "diagrams: drawn · 1 too large, shown as text".to_string(),
                (true, n) => format!("diagrams: drawn · {n} too large, shown as text"),
            });
            app.relayout();
            Outcome::Redraw
        }

        Action::TableScroll { block, delta } => {
            let block = block.or_else(|| {
                (0..app.doc.block_count())
                    .map(|i| BlockIdx(i as u32))
                    .find(|&b| {
                        app.table_max_offset(b) > 0
                            && app.layout.height(b) > 0
                            && app.layout.row_start(b)
                                < app.view.scroll_row + u32::from(app.text_h())
                            && app.layout.row_start(b) + app.layout.content_height(&app.doc, b)
                                > app.view.scroll_row
                    })
            });
            let Some(b) = block.filter(|&b| app.table_max_offset(b) > 0) else {
                return Outcome::Idle;
            };
            if !app.wrap_tables {
                app.wrap_tables = true;
                app.relayout();
                app.view.reveal(
                    &app.doc,
                    &app.layout,
                    app.doc.node_for_block(b).doc.start,
                    app.text_h(),
                    Where::Top,
                );
            }
            let next = i64::from(app.table_offset(b)) + i64::from(delta) * 8;
            let next = u32::try_from(next.clamp(0, i64::from(app.table_max_offset(b))))
                .expect("clamped table offset");
            app.table_offsets.insert(b, next);
            Outcome::Redraw
        }
        Action::TableToggle => {
            app.wrap_tables = !app.wrap_tables;
            app.note = Some(
                if app.wrap_tables {
                    "tables: columns"
                } else {
                    "tables: cards"
                }
                .to_string(),
            );
            app.relayout();
            Outcome::Redraw
        }

        // Home-only actions never reach the reader.
        _ => Outcome::Idle,
    }
}

/// `%`: the footnote's other end.
///
/// The last reference-or-definition at or above the view decides where you
/// are: under a reference, `%` takes you to its definition; inside a
/// definition, back to its first reference; above everything, to the first
/// reference in the document. Either way a history entry is pushed, so
/// `Ctrl-O` returns — a jump is a link follow in spirit.
/// The `[^name]` reference containing doc byte `byte`, and where its
/// definition starts — `None` for a mark with no footnote text.
///
/// A reference is literal text: `footnote_refs` reports where each starts,
/// and its painted width is `[^` + the name + `]`. Two references to one
/// name share one definition.
pub(crate) fn footnote_at(
    doc: &carrel_core::Document,
    byte: u32,
) -> Option<(Box<str>, Option<u32>)> {
    let (name, _) = doc.footnote_refs().into_iter().find(|(name, start)| {
        let end = start.saturating_add(u32::try_from(name.len() + 3).unwrap_or(u32::MAX));
        (*start..end).contains(&byte)
    })?;
    let def = doc
        .footnote_defs()
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, at)| at);
    Some((name, def))
}

/// The context menu's "Go to the footnote text": the definition of the
/// reference the pointer was on. `%` asks the top of the view which
/// reference it means; a pointer has already said.
fn footnote_jump_at(app: &mut App, byte: u32, h: u16) -> Outcome {
    let Some((_, Some(def))) = footnote_at(&app.doc, byte) else {
        // A menu built for a parse the document outlived (a reload between
        // the right-click and the pick), or a mark with no text — which the
        // menu never offers.
        return Outcome::Idle;
    };
    app.push_here();
    app.reveal_byte(def, h, crate::action::Where::Top);
    Outcome::Redraw
}

fn footnote_jump(app: &mut App, h: u16) -> Outcome {
    let refs = app.doc.footnote_refs();
    let defs = app.doc.footnote_defs();
    if refs.is_empty() {
        app.note = Some("no footnotes in this document".into());
        return Outcome::Redraw;
    }
    let byte = app
        .doc
        .node_for_block(app.layout.block_at_row(app.view.scroll_row))
        .doc
        .start;
    let mut marks: Vec<(u32, bool, &str)> = refs
        .iter()
        .map(|(n, at)| (*at, false, n.as_ref()))
        .chain(defs.iter().map(|(n, at)| (*at, true, n.as_ref())))
        .collect();
    marks.sort_unstable_by_key(|m| m.0);
    let governing = marks.iter().rev().find(|m| m.0 <= byte).copied();
    let target = if let Some((_, true, name)) = governing {
        // Inside a definition: back to its first reference.
        refs.iter()
            .find(|(n, _)| n.as_ref() == name)
            .map(|(_, at)| *at)
    } else {
        // Under a reference (or past every mark): to its definition. Past
        // the last mark wraps to the first pair, like `/` wrapping.
        let name = if let Some((_, _, name)) = governing {
            name
        } else {
            refs[0].0.as_ref()
        };
        defs.iter()
            .find(|(d, _)| d.as_ref() == name)
            .map(|(_, at)| *at)
    };
    let Some(target) = target else {
        return Outcome::Idle;
    };
    app.push_here();
    app.reveal_byte(target, h, crate::action::Where::Top);
    Outcome::Redraw
}

/// The union of open intervals `(from, to)`, as disjoint spans in order.
///
/// Open at both ends, so two spans that only touch are not one: the byte
/// they meet at is inside neither, and a block starting there is visible.
fn merge_open_spans(mut spans: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    spans.retain(|&(from, to)| from < to);
    spans.sort_unstable();
    let mut out: Vec<(u32, u32)> = Vec::with_capacity(spans.len());
    for (from, to) in spans {
        match out.last_mut() {
            Some(last) if from < last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

/// The links pane's rows (`forward_rows`), counted by kind, for the info
/// card. One row, one link: the card once counted for itself — every
/// `://` destination, repeats and all, and nothing for a `mailto:` — and
/// said 24 where the pane listed 23.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkCounts {
    /// Destinations beside the document: a relative path, a placed note.
    pub local: usize,
    /// Destinations with a scheme, which carrel copies and never opens.
    pub external: usize,
    /// `[[wikilinks]]` no note was found for.
    pub unresolved: usize,
}

impl LinkCounts {
    fn of(app: &App) -> Self {
        let mut counts = Self::default();
        for row in forward_rows(app) {
            if row.target.is_some() {
                counts.local += 1;
            } else if has_scheme(&row.dest) {
                counts.external += 1;
            } else {
                counts.unresolved += 1;
            }
        }
        counts
    }
}

impl std::fmt::Display for LinkCounts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} local · {} external", self.local, self.external)?;
        if self.unresolved > 0 {
            write!(f, " · {} unresolved", self.unresolved)?;
        }
        Ok(())
    }
}

/// Every distinct destination the open document points at, in reading order.
///
/// Resolution is exactly the reader's own rule — wikilinks through
/// `wiki::resolve`, relative links against the document's directory,
/// fragments stripped — so a row that says it opens really opens. Bare
/// `#fragment` links are internal navigation, not destinations, and are
/// skipped; duplicates collapse onto their first occurrence.
///
/// One pass over the links and one over the inlines: a page of twenty
/// thousand distinct links used to compare each against every row before
/// it and walk the document for each label, half a second a call.
fn forward_rows(app: &App) -> Vec<ForwardRow> {
    let dir = app.doc_dir();
    let index = app
        .home_stash
        .as_deref()
        .map_or(&[][..], |h| h.entries.as_slice());
    // For a wikilink this document's own pass could not place: the folder
    // is listed once for all of them, not once each.
    let mut pass = crate::wiki::Resolver::new(&dir, index).within(app.library_root());
    // Each link's first visible run, found in one walk.
    let mut first_run: Vec<Option<std::ops::Range<u32>>> = vec![None; app.doc.links.len()];
    for inl in app.doc.nodes.iter().flat_map(|n| n.inlines.iter()) {
        if let Some(slot) = inl.link.and_then(|id| first_run.get_mut(id.0 as usize))
            && slot.is_none()
        {
            *slot = Some(inl.doc.clone());
        }
    }
    // A destination written twice resolves to the same place twice, so the
    // second is a duplicate before the disk is asked anything.
    let mut asked: std::collections::HashSet<(bool, &str)> = std::collections::HashSet::new();
    let mut seen: std::collections::HashSet<(&str, Option<PathBuf>)> =
        std::collections::HashSet::new();
    let mut rows: Vec<ForwardRow> = Vec::new();
    for (i, link) in app.doc.links.iter().enumerate() {
        let id = LinkId(u32::try_from(i).unwrap_or(u32::MAX));
        if link.starts_with('#') {
            continue;
        }
        let wikilink = app.doc.is_wikilink(id);
        if !asked.insert((wikilink, link)) {
            continue;
        }
        let target = if wikilink {
            app.wiki.get(&id).cloned().or_else(|| pass.resolve(link))
        } else if has_scheme(link) {
            // `mailto:` and `tel:` have a scheme and no `://`; reading
            // them as file names beside the document listed them as local.
            None
        } else {
            let bare = link.split(['#', '?']).next().unwrap_or(link);
            (!bare.is_empty()).then(|| crate::links::resolve_local(&dir, bare))
        };
        if !seen.insert((link, target.clone())) {
            continue;
        }
        // The link's first visible run is its label, when that differs from
        // the destination itself.
        let label = first_run[i]
            .as_ref()
            .map(|run| app.doc.text[run.start as usize..run.end as usize].to_string())
            .filter(|t| !t.is_empty() && t.as_str() != &**link);
        rows.push(ForwardRow {
            dest: link.to_string(),
            label,
            target,
        });
    }
    rows
}

/// Back to the library, if we came from it. Entries, filter, and selection
/// are exactly as they were left; opened directly, `q` quits like a pager.
/// Point the home screen at `root`, with whatever the index cache already
/// knows about it painted first.
///
/// The picker's own choose path does this too and then PERSISTS the root;
/// this one does not, which is the difference between "take me here" and
/// "this is where I read".
fn go_to_root(app: &mut App, root: std::path::PathBuf) -> Outcome {
    if !root.is_dir() {
        if let Some(h) = app.home_mut() {
            h.note = Some(format!("not a folder: {}", root.display()));
        }
        return Outcome::Redraw;
    }
    let cached = crate::scan::load_cache(&root);
    if let Some(h) = app.home_mut() {
        h.set_root(root, cached);
    }
    Outcome::Redraw
}

fn close_file(app: &mut App) -> Outcome {
    if app.notes.draft.is_some() {
        app.note = Some(LEAVE_WITH_DRAFT.into());
        return Outcome::Redraw;
    }
    app.save_position();
    let Some(h) = app.home_stash.take() else {
        return Outcome::Quit;
    };
    app.screen = Screen::Home(h);
    // The document's panes go with it — the same list `open_path` uses. A
    // click on the status row's `⌂` or `q` is chrome, so it reaches here
    // with a list pane or the info card still up — which then sat over the
    // file list holding the keys, describing a document no longer open.
    // Settings stays: it is the app's, and the home screen has it too.
    app.close_document_panes();
    app.matches = None;
    app.selected_link = None;
    app.history.clear();
    app.future.clear();
    app.desks.clear();
    app.on_desk = None;
    Outcome::Redraw
}

fn go_back(app: &mut App) -> Outcome {
    let Some((prev, anchor)) = app.history.pop() else {
        return Outcome::Idle;
    };
    let from = app.location();
    if go_to(app, &prev, anchor)
        && let Some(from) = from
    {
        app.future.push(from);
    }
    Outcome::Redraw
}

/// `Back`'s mirror: return to where the last `Back` came from.
fn go_forward(app: &mut App) -> Outcome {
    let Some((next, anchor)) = app.future.pop() else {
        return Outcome::Idle;
    };
    let from = app.location();
    if go_to(app, &next, anchor)
        && let Some(from) = from
    {
        // Not `push_history`: that would empty the rest of the way forward.
        app.history.push(from);
    }
    Outcome::Redraw
}

/// `Back`, as many times as it takes to reach history entry `index` — a
/// click on a segment of the trail. One step at a time, so the way forward
/// is exactly what pressing `Back` that many times would have left.
fn go_back_to(app: &mut App, index: usize) -> Outcome {
    if index >= app.history.len() {
        return Outcome::Idle; // a segment from a frame the trail outlived
    }
    while app.history.len() > index {
        go_back(app);
    }
    Outcome::Redraw
}

/// Go to a history entry. Says whether the reader is now there.
fn go_to(app: &mut App, to: &Path, place: Place) -> bool {
    // A same-document entry resolves against the current parse, including
    // any watched rewrite. No second read or annotation reload is needed.
    if app.file.as_deref() == Some(to)
        || (to == Path::new("(stdin)") && app.showing_pipe())
        || desk_index(to).is_some_and(|i| app.on_desk == Some(i))
    {
        app.land_on(place.resolve(&app.doc).0);
        return true;
    }
    // A generated page: reopened from its kept source, with the sections
    // that were expanded still expanded.
    if let Some(i) = desk_index(to) {
        return app.reopen_desk(i, place);
    }
    // A piped document: no file to re-read, but the text was retained for
    // exactly this. Re-parse from memory and become pathless again; the
    // label follows whether the stream is still arriving.
    if to == Path::new("(stdin)")
        && let Some(src) = app.piped.clone()
    {
        app.save_position();
        app.stash_pathless_state();
        app.close_document_panes();
        app.forget_derived_state();
        app.marks.clear();
        app.matches = None;
        app.results_root = None;
        app.mtime = None;
        app.diff_ok = app.diff_forced.unwrap_or(true);
        app.file = None;
        app.on_desk = None;
        app.notes = crate::annotation_state::Notes {
            entries: std::mem::take(&mut app.piped_notes),
            ..crate::annotation_state::Notes::default()
        };
        app.path = app.pipe_label();
        app.reload_from(&src);
        app.set_marks_from(&app.piped_marks.clone());
        if app.apply_fold_keys(&app.piped_folds.clone()) {
            app.relayout();
        }
        app.land_on(place.resolve(&app.doc).0);
        app.announce_pipe_stop();
        return true;
    }
    match app.open_path(to) {
        Ok(()) => {
            app.land_on(place.resolve(&app.doc).0);
            true
        }
        Err(e) => {
            // Said the same way in both directions: `Forward` comes through
            // here too, and "cannot go back" was wrong for it.
            app.note = Some(format!(
                "cannot return to {}: {}",
                to.display(),
                open_failure_reason(&e)
            ));
            false
        }
    }
}

fn link_step(app: &mut App, n: i32, h: u16) -> Outcome {
    // Moving off the link abandons any pending confirmation.
    app.pending_open = None;
    let Ok(len) = i64::try_from(app.doc.links.len()) else {
        return Outcome::Idle;
    };
    if len == 0 {
        return Outcome::Idle;
    }
    let cur = match app.selected_link {
        Some(LinkId(i)) => (i64::from(i) + i64::from(n)).rem_euclid(len),
        // The first step lands ON the first link forward, the last backward.
        None => {
            if n >= 0 {
                0
            } else {
                len - 1
            }
        }
    };
    let id = LinkId(u32::try_from(cur).unwrap_or(0));
    app.selected_link = Some(id);
    if let Some(pos) = app.link_pos(id) {
        app.reveal_byte(pos, h, Where::Middle);
    }
    Outcome::Redraw
}

/// The longest URL carrel will put on the clipboard.
///
/// The same cap the OSC 8 pass uses, for the same reason: a document that
/// wants more than this is not describing a link a person meant to follow.
const MAX_URL: usize = 2048;

/// Does this destination carry a URI scheme at all?
///
/// RFC 3986: `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )` before the colon.
/// Two characters minimum, so a Windows-shaped `C:\path` stays a path.
#[must_use]
pub(crate) fn has_scheme(dest: &str) -> bool {
    let Some((scheme, _)) = dest.split_once(':') else {
        return false;
    };
    scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Fold or unfold whatever `byte` is inside, if it is inside anything
/// foldable. `true` when something changed.
///
/// A `<details>` summary folds its region exactly as a heading folds its
/// section — the two markers look alike, so they must behave alike — and a
/// summary wins, because it is the more specific of the two.
fn fold_at(app: &mut App, byte: u32) -> bool {
    if app.doc.block_count() == 0 {
        return false;
    }
    if let Some((i, _)) = app
        .doc
        .details
        .iter()
        .enumerate()
        .find(|(_, r)| r.summary.contains(&byte))
    {
        let i = u32::try_from(i).unwrap_or(u32::MAX);
        if !app.folded_details.remove(&i) {
            app.folded_details.insert(i);
        }
        app.after_fold_change();
        return true;
    }
    let node = app.doc.node_for_block(app.doc.block_at_doc(DocByte(byte)));
    if matches!(node.kind, carrel_core::NodeKind::Heading { .. }) {
        let id = node.id;
        if !app.folded.remove(&id) {
            app.folded.insert(id);
        }
        app.after_fold_change();
        return true;
    }
    false
}

/// Copy an external destination to the clipboard, and say so.
///
/// Carrel does not launch a browser. Handing a URL to the desktop would mean
/// spawning a program on behalf of a document carrel did not write — usually
/// one an agent assembled out of pages nobody read — and deciding, for every
/// scheme anyone invents, whether that program should see it. Copying decides
/// nothing: the destination goes to the clipboard and you paste it where you
/// meant it to go.
///
/// Control characters are stripped rather than escaped, exactly as the OSC 8
/// pass strips them, because the clipboard is pasted into a shell as often as
/// into a browser and a URL never legitimately contains one.
fn copy_link(app: &mut App, dest: &str) -> Outcome {
    let url = Clip::line(dest);
    if url.is_empty() || url.len() > MAX_URL {
        app.note = Some("that link is too long to copy".to_string());
        return Outcome::Redraw;
    }
    app.clipboard = Some(url);
    app.note = Some("copied the link".to_string());
    Outcome::Redraw
}

fn link_follow(app: &mut App) -> Outcome {
    let Some(id) = app.selected_link else {
        return Outcome::Idle;
    };
    let url = app.doc.links[id.0 as usize].to_string();
    // A wikilink's destination is a note name, resolved at open time — not a
    // path relative to this file and never a URI.
    if app.doc.is_wikilink(id) {
        return wiki_follow(app, id, &url);
    }
    // External targets are the terminal's job via OSC 8. A reader does not
    // spawn programs — so an external destination is COPIED, and pasting it
    // where you want it is one keystroke you were going to make anyway.
    if has_scheme(&url) {
        return copy_link(app, &url);
    }
    // A piped document has no path; the sentinel's parent is the empty
    // path, so relative targets resolve against the working directory, and
    // `go_back` recognises it to return to the retained text.
    let here = app.file.clone().unwrap_or_else(|| PathBuf::from("(stdin)"));
    // `#section` jumps within this document; `notes.md#section` opens the
    // file, then jumps. Fragments resolve through the core's GitHub-style
    // slugs, so both frontends agree on where a link lands.
    let (bare, frag) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url.as_str(), None),
    };
    if bare.is_empty() {
        let Some(frag) = frag.filter(|f| !f.is_empty()) else {
            app.note = Some("nothing to follow".into());
            return Outcome::Redraw;
        };
        let from = app.location();
        let jumped = if let Some(row) = line_fragment(frag) {
            jump_to_line(app, row);
            true
        } else {
            jump_to_fragment(app, frag)
        };
        if jumped && let Some((from, anchor)) = from {
            app.push_history(from, anchor);
        }
        return Outcome::Redraw;
    }
    // A results document is pathless like a pipe, but its links are library
    // paths: they resolve against the searched root, never against the
    // working directory a pipe uses.
    // The name as written, else percent-decoded — see `links::resolve_local`.
    // Resolved BEFORE the containment check, so an encoded `..` is judged as
    // the path it really is.
    let target = match app.results_root.clone() {
        Some(root) if app.file.is_none() => crate::links::resolve_local(&root, bare),
        _ => crate::links::resolve_local(here.parent().unwrap_or(Path::new(".")), bare),
    };
    if app.escapes_library(&target) && !app.confirmed_open(id, &target) {
        return app.ask_before_leaving(id, &target);
    }
    // Capture the outgoing text's place before opening replaces the parse.
    let from = app.location();
    match app.open_path(&target) {
        Ok(()) => {
            if let Some((from, anchor)) = from {
                app.push_history(from, anchor);
            }
            // A missing fragment in an opened file is not an error: you are
            // in the right document, at the top, and the note says why.
            if let Some(f) = frag.filter(|f| !f.is_empty()) {
                if let Some(row) = line_fragment(f) {
                    jump_to_line(app, row);
                } else {
                    jump_to_fragment(app, f);
                }
            }
            Outcome::Redraw
        }
        Err(e) => {
            app.note = Some(format!(
                "cannot open {}: {}",
                target.display(),
                open_failure_reason(&e)
            ));
            Outcome::Redraw
        }
    }
}

/// What a single OSC 52 write may carry.
///
/// Terminals cap the length of an OSC string; past it they truncate, or drop
/// back to printing the tail as literal text on the user's screen. A copy
/// this large is a mis-drag or a generated blob, not something anyone is
/// pasting.
pub const CLIPBOARD_MAX: usize = 100_000;

/// Text cleaned for the clipboard — the only thing [`App::clipboard`] holds.
///
/// The field is private, so the only ways in are [`Clip::text`] and
/// [`Clip::line`] and no copy path can forget to clean. `copy_link` and
/// `copy_line` each filtered on their own while `y`, a mouse selection and
/// "copy as a quote" did not, and a code block hiding `ESC [201~`, Ctrl-U
/// and a `curl …|sh` went to the clipboard byte for byte — ending a
/// bracketed paste early and running what the screen never showed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip(String);

impl Clip {
    /// Multi-line content; see [`carrel_state::clip::text`].
    #[must_use]
    pub fn text(s: &str) -> Self {
        Self(carrel_state::clip::text(s))
    }

    /// A one-line field — a path, a URL, a reference; see
    /// [`carrel_state::clip::line`].
    #[must_use]
    pub fn line(s: &str) -> Self {
        Self(carrel_state::clip::line(s))
    }
}

impl std::ops::Deref for Clip {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl PartialEq<&str> for Clip {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

/// Fill the clipboard outbox from the current selection — or say why not.
fn copy_selection(app: &mut App) {
    let Some(sel) = app.selection.clone() else {
        return;
    };
    if sel.is_empty() {
        return;
    }
    if (sel.end - sel.start) as usize > CLIPBOARD_MAX {
        app.note = Some("selection too large to copy".into());
        return;
    }
    // Through `copy_text`, not a raw slice: the frontmatter card pastes in
    // the author's spelling, not its alignment padding.
    let Some(text) = app.doc.copy_text(sel.clone()) else {
        return;
    };
    let text = Clip::text(&text);
    app.note = Some(format!("copied {} characters", text.chars().count()));
    app.clipboard = Some(text);
}

impl App {
    /// The open file's path the way someone in this session would name it:
    /// relative to where `carrel` was run when it is inside that folder —
    /// which is where the agent being told about it is sitting too — and
    /// absolute otherwise. `None` for a document with no file behind it.
    #[must_use]
    pub fn reference_path(&self) -> Option<String> {
        let file = self.file.as_deref()?;
        let abs = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
        let shown = self
            .launch_dir
            .as_deref()
            .and_then(|here| abs.strip_prefix(here).ok())
            .filter(|rel| !rel.as_os_str().is_empty())
            .map_or(abs.as_path(), |rel| rel);
        Some(shown.display().to_string())
    }

    /// `PLAN.md:42` for a doc byte. The line is left off for a document
    /// carrel adapted from a diff: its lines are not the file's lines, and a
    /// number that points at the wrong line is worse than none.
    fn reference_at(&self, byte: u32) -> Option<String> {
        let path = self.reference_path()?;
        if self.diff_ok {
            return Some(path);
        }
        Some(format!("{path}:{}", self.doc.line_of(DocByte(byte))))
    }

    /// The headings above a doc byte, outermost first, as text.
    fn section_names(&self, byte: u32) -> Vec<&str> {
        self.doc
            .section_path(byte)
            .into_iter()
            .map(|id| {
                let n = &self.doc.nodes[id.0 as usize];
                self.doc.text[n.doc.start as usize..n.doc.end as usize].trim()
            })
            .collect()
    }
}

/// Put `text` on the clipboard and say what was sent. One line, no control
/// characters and no soft hyphens: this is pasted into a prompt or a shell.
fn copy_line(app: &mut App, text: &str) -> Outcome {
    let text = Clip::line(text);
    app.note = Some(format!("copied {}", &*text));
    app.clipboard = Some(text);
    Outcome::Redraw
}

fn copy_reference(app: &mut App, byte: u32) -> Outcome {
    if let Some(reference) = app.reference_at(byte) {
        return copy_line(app, &reference);
    }
    app.note = Some("this document has no file to point at".into());
    Outcome::Redraw
}

fn copy_section_link(app: &mut App, byte: u32) -> Outcome {
    let Some(path) = app.reference_path() else {
        app.note = Some("this document has no file to point at".into());
        return Outcome::Redraw;
    };
    let fragment = app
        .doc
        .section_path(byte)
        .last()
        .and_then(|&id| app.doc.fragment_for(id))
        .filter(|f| !f.is_empty());
    if let Some(f) = fragment {
        return copy_line(app, &format!("{path}#{f}"));
    }
    app.note = Some("there is no heading above this to link to".into());
    Outcome::Redraw
}

/// The selection as a markdown quote, signed with where it came from:
///
/// ```text
/// > the selected text,
/// > line for line
///
/// — PLAN.md:42 (Rollout › Step 3)
/// ```
fn copy_quote(app: &mut App) -> Outcome {
    let Some(sel) = app.selection.clone().filter(|s| !s.is_empty()) else {
        app.note = Some("select some text first".into());
        return Outcome::Redraw;
    };
    // Through `copy_text`, not a raw slice: the frontmatter card pastes in
    // the author's spelling, not its alignment padding.
    let Some(text) = app.doc.copy_text(sel.clone()) else {
        return Outcome::Idle;
    };
    let mut out = String::new();
    for line in text.trim_end().lines() {
        out.push('>');
        if !line.trim().is_empty() {
            out.push(' ');
            out.push_str(line.trim_end());
        }
        out.push('\n');
    }
    // The signature is one line however the file and its headings are
    // named: a newline in a file name ended the quote and put a command
    // line of the file's choosing on the next row of the paste.
    let source = Clip::line(
        &app.reference_at(sel.start)
            .unwrap_or_else(|| app.path.clone()),
    );
    let sections = Clip::line(&app.section_names(sel.start).join(" \u{203a} "));
    out.push_str("\n\u{2014} ");
    out.push_str(&source);
    if !sections.is_empty() {
        out.push_str(" (");
        out.push_str(&sections);
        out.push(')');
    }
    out.push('\n');
    if out.len() > CLIPBOARD_MAX {
        app.note = Some("selection too large to copy".into());
        return Outcome::Redraw;
    }
    app.note = Some(format!("copied a quote from {}", &*source));
    app.clipboard = Some(Clip::text(&out));
    Outcome::Redraw
}

/// The word around `byte`, or `None` on a cell that is not part of one: the
/// run of letters, digits, `_` and `-`, counted in CLUSTERS — a letter and
/// the combining marks on it are one thing to the reader, so an accent
/// typed as its own character belongs to its letter and the word goes on
/// through it. A soft hyphen (U+00AD) is part of the word it divides: it is
/// invisible unless a row ends at it, and the word reads whole.
fn word_range_at(text: &str, byte: u32) -> Option<std::ops::Range<u32>> {
    use unicode_segmentation::UnicodeSegmentation;

    let mut at = byte as usize;
    if at >= text.len() {
        return None;
    }
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    // White space is in no word: the stretch below would end AT it and be
    // the word before, which a double click on a gap then selected.
    if text[at..].chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    // No word crosses white space, so only the stretch between the nearest
    // two is segmented — not the document.
    let from = text[..at]
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let to = at
        + text[at..]
            .find(char::is_whitespace)
            .unwrap_or(text.len() - at);
    let is_word = |cluster: &str| {
        cluster
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '\u{AD}'))
    };
    let range = |s: usize, e: usize| {
        Some(u32::try_from(s).unwrap_or(0)..u32::try_from(e).unwrap_or(u32::MAX))
    };
    let mut start = None;
    for (i, cluster) in text.get(from..to)?.grapheme_indices(true) {
        let s = from + i;
        if is_word(cluster) {
            start.get_or_insert(s);
        } else if at < s {
            // The run holding `at` ended here.
            return range(start?, s);
        } else {
            start = None;
            if at < s + cluster.len() {
                return None;
            }
        }
    }
    range(start?, to)
}

/// Follow a `[[wikilink]]`: the file was resolved at open time, the fragment
/// goes through the same slug jump as ordinary links.
fn wiki_follow(app: &mut App, id: LinkId, url: &str) -> Outcome {
    let (bare, frag) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let Some(here) = app.file.clone() else {
        app.note = Some("a document read from a pipe cannot follow a [[link]]".into());
        return Outcome::Redraw;
    };
    if bare.is_empty() {
        // [[#Heading]] — an in-document jump.
        let Some(frag) = frag.filter(|f| !f.is_empty()) else {
            app.note = Some("nothing to follow".into());
            return Outcome::Redraw;
        };
        let anchor = Place::kept(&app.doc, DocByte(app.view.anchor));
        if jump_to_wiki_fragment(app, frag) {
            app.push_history(here, anchor);
        }
        return Outcome::Redraw;
    }
    // A note outside the folder was never looked for; where its name leads
    // is asked about first, as for a markdown link out of the folder.
    let placed = app.wiki.get(&id).cloned();
    // Known to lead outside by its spelling alone, so asked about whether
    // or not anything is there: answering "no such file" at once told a
    // document what exists outside the folder.
    let outside = placed.is_none();
    let Some(target) = placed.or_else(|| app.wiki_outside(bare)) else {
        app.note = Some(format!("no document named '{bare}' in this folder"));
        return Outcome::Redraw;
    };
    // A wikilink's first resolution rule is `here_dir.join(name)`, so
    // `[[../../etc/passwd]]` escapes exactly as a markdown link does.
    if (outside || app.escapes_library(&target)) && !app.confirmed_open(id, &target) {
        return app.ask_before_leaving(id, &target);
    }
    let anchor = Place::kept(&app.doc, DocByte(app.view.anchor));
    match app.open_path(&target) {
        Ok(()) => {
            app.push_history(here, anchor);
            if let Some(f) = frag.filter(|f| !f.is_empty()) {
                jump_to_wiki_fragment(app, f);
            }
        }
        Err(e) => {
            app.note = Some(format!(
                "cannot open {}: {}",
                target.display(),
                open_failure_reason(&e)
            ));
        }
    }
    Outcome::Redraw
}

/// What a relative link destination names on disk.
pub(crate) enum LocalLink {
    /// Somewhere outside `root`: not looked at, so nothing is known.
    Outside,
    /// Nothing, under any of the names it might mean.
    Missing,
    /// This file.
    File(PathBuf),
}

/// Look for the file `bare` (a destination, its `#fragment` taken off)
/// names beside a document in `dir`, which is absolute.
///
/// Every name the link might mean is folded WITHOUT touching the disk
/// first. If any of them leaves `root` the link is not looked at — not
/// judged, and not probed either: a document is untrusted, and a `stat` of
/// wherever it points (a network mount, another user's files) is a thing
/// it should not be able to make a reader do by being opened.
pub(crate) fn local_link(dir: &Path, root: Option<&Path>, bare: &str) -> LocalLink {
    let paths: Vec<PathBuf> = crate::links::candidates(bare)
        .iter()
        .map(|n| crate::wiki::fold_lexically(&dir.join(n)))
        .collect();
    if root.is_some_and(|root| !paths.iter().all(|n| n.starts_with(root))) {
        return LocalLink::Outside;
    }
    paths
        .into_iter()
        .find(|n| n.exists())
        .map_or(LocalLink::Missing, LocalLink::File)
}

/// `[[Note#Some Heading]]` carries heading TEXT, not a slug (Obsidian's
/// convention). Try it as written first — someone may write the slug — then
/// slugged the same way the core slugs headings.
fn jump_to_wiki_fragment(app: &mut App, frag: &str) -> bool {
    if app.doc.fragment_target(frag).is_some() {
        return jump_to_fragment(app, frag);
    }
    let slug: String = frag
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect();
    jump_to_fragment(app, &slug)
}

/// Scroll the heading `#frag` names to the top of the view. `false` (with a
/// note) when no heading matches.
/// A `#L12` fragment (GitHub's own anchor shape) names a 1-based row;
/// anything else is a heading slug for [`jump_to_fragment`].
fn line_fragment(frag: &str) -> Option<u32> {
    frag.strip_prefix('L')
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&n| n >= 1)
}

/// Go to a 1-based line OF THE FILE — what `notes.md:42`, a `#L42` link and
/// a search hit's line number all mean.
///
/// This used to scroll to visual ROW 42, the way `42G` does, which is the
/// same place only while nothing wraps and nothing is hidden: a hit on line
/// 120 of a document with long paragraphs landed screens away from it. The
/// line is mapped through the provenance table to the text it displays, and
/// goes through the reveal gate like every other byte-targeted jump, so a
/// collapsed section opens for it.
fn jump_to_line(app: &mut App, line: u32) {
    let h = app.text_h();
    let at = app.doc.line_start(line).0;
    app.reveal_byte(at, h, Where::Top);
}

fn jump_to_fragment(app: &mut App, frag: &str) -> bool {
    // As written, then percent-decoded: a link to a heading with an accent
    // in it is written `#caf%C3%A9` by every tool that writes links.
    let target = app
        .doc
        .fragment_target(frag)
        .or_else(|| crate::links::percent_decoded(frag).and_then(|f| app.doc.fragment_target(&f)));
    let Some(at) = target else {
        app.note = Some(format!("no such section: #{frag}"));
        return false;
    };
    let h = app.text_h();
    app.reveal_byte(at, h, Where::Top);
    true
}

fn search_key(app: &mut App, k: SearchKey, h: u16) -> Outcome {
    if !app.searching() {
        return Outcome::Idle;
    }
    match k {
        SearchKey::Recall(direction) => {
            let Mode::Search { input, .. } = &mut app.mode else {
                return Outcome::Idle;
            };
            if !app.search_history.recall(input, direction) {
                return Outcome::Idle;
            }
            app.rerun_search();
        }
        SearchKey::Char(c) => {
            app.search_history.browsing = None;
            if let Mode::Search { input, .. } = &mut app.mode {
                input.push(c);
            }
            app.rerun_search();
        }
        SearchKey::Backspace | SearchKey::DeleteWord | SearchKey::Clear => {
            app.search_history.browsing = None;
            if let Mode::Search { input, .. } = &mut app.mode {
                erase_input(input, k, false);
            }
            app.rerun_search();
        }
        SearchKey::Accept => {
            let Mode::Search { dir, input, .. } = &app.mode else {
                return Outcome::Idle;
            };
            let dir = *dir;
            app.search_history.record(input);
            app.mode = Mode::Normal;
            if app.matches.as_ref().is_some_and(|m| !m.ranges.is_empty()) {
                let step = if dir == Direction::Forward { 1 } else { -1 };
                return update(app, Action::MatchStep(step));
            }
        }
        SearchKey::Cancel => {
            app.search_history.browsing = None;
            let Mode::Search { saved, .. } = &app.mode else {
                return Outcome::Idle;
            };
            let saved = *saved;
            app.mode = Mode::Normal;
            app.matches = None;
            app.view.set_anchor(saved);
            app.view.restore(&app.doc, &app.layout, h);
        }
    }
    Outcome::Redraw
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    /// Ctrl-W's cut, readline's `unix-word-rubout` over grapheme clusters.
    #[test]
    fn rubout_takes_trailing_space_then_one_word_and_never_splits_a_cluster() {
        let cut = |s: &str, path: bool| s[..rubout_start(s, path)].to_string();
        assert_eq!(cut("", false), "", "empty stays empty");
        assert_eq!(cut("   ", false), "", "only whitespace goes whole");
        assert_eq!(cut("one two", false), "one ");
        assert_eq!(cut("one two  ", false), "one ", "trailing space first");
        assert_eq!(cut("one\ttwo", false), "one\t");
        // A script with no spaces is one word, as readline reads it.
        assert_eq!(cut("你好 世界", false), "你好 ");
        assert_eq!(cut("世界", false), "");
        // A ZWJ sequence, a skin tone and a combining accent are each one
        // cluster: the word goes whole and none is left half-erased.
        assert_eq!(cut("go 👩\u{200d}💻👍🏽", false), "go ");
        assert_eq!(cut("cafe\u{301} bar", false), "cafe\u{301} ");
        assert_eq!(cut("x cafe\u{301}", false), "x ");
        // A space carrying a combining mark is a visible accent, not
        // whitespace, so it joins the word on both sides of it.
        assert_eq!(cut("a \u{301}b", false), "");
        // Outside the picker a slash is just a character.
        assert_eq!(cut("~/notes/drafts/", false), "");
        // In the picker it is a boundary: one component per press, and the
        // folder keeps its trailing slash.
        assert_eq!(cut("~/notes/drafts/", true), "~/notes/");
        assert_eq!(cut("~/notes/drafts", true), "~/notes/");
        assert_eq!(cut("~/notes/", true), "~/");
        assert_eq!(cut("~/", true), "");
        assert_eq!(cut("/", true), "");
        assert_eq!(cut("/home//", true), "/");
    }

    #[test]
    fn hints_toggle_flips_and_persists_only_into_the_injected_dir() {
        let cfg = tempfile::tempdir().unwrap();
        let mut a = App::new("t.md".into(), Document::parse("# T"), 40, 10);
        assert!(a.hints, "on by default");
        update(&mut a, Action::HintsToggle);
        assert!(!a.hints);
        // No config_dir — nothing persisted anywhere.
        a.config_dir = Some(cfg.path().into());
        update(&mut a, Action::HintsToggle);
        assert!(a.hints);
        assert_eq!(crate::config::load_hints_in(cfg.path()), Some(true));
    }

    const SRC: &str =
        "# T\n\nalpha beta gamma delta epsilon zeta eta theta iota kappa\n\n- one\n- two\n";

    /// 20x6 leaves a 19x5 text area — narrow and short enough that this
    /// document actually scrolls, which several tests below depend on.
    fn app() -> App {
        App::new("t.md".into(), Document::parse(SRC), 20, 6)
    }

    /// **The settings pane shows every preference and writes it.**
    ///
    /// Carrel had nine config keys and named the file in no menu row, no
    /// help line and not in `--help` — only in the README, which is exactly
    /// where the reader this is for will never look.
    /// A folder typed relative is kept absolute, with no trailing slash and
    /// no `.` or `..` left in it.
    #[test]
    fn a_folder_typed_relative_is_kept_absolute() {
        let cwd = Path::new("/home/ada/notes");
        for (typed, kept) in [
            ("sub/leaf/", "/home/ada/notes/sub/leaf"),
            ("./x/", "/home/ada/notes/x"),
            ("../x/", "/home/ada/x"),
            ("/srv/docs/", "/srv/docs"),
            ("/srv/./docs/../docs", "/srv/docs"),
        ] {
            assert_eq!(
                rooted(Path::new(typed), Some(cwd)),
                Path::new(kept),
                "{typed}"
            );
        }
        assert_eq!(rooted(Path::new("x"), None), Path::new("x"));
    }

    /// Enter and a click only step the text width UP, so from the widest
    /// setting they went nowhere — and the pane names no key for narrower.
    /// One more step from the whole window starts over at the narrowest.
    #[test]
    fn the_text_width_setting_starts_over_from_the_whole_window() {
        let mut a = App::new("t.md".into(), Document::parse("# T\n\nbody\n"), 100, 30);
        update(&mut a, Action::SettingsToggle);
        let at = settings_rows(&a)
            .iter()
            .position(|r| r.key == Setting::TextWidth)
            .unwrap();
        update(&mut a, Action::SettingsMove(i32::try_from(at).unwrap()));
        let mut seen = vec![a.max_width];
        for _ in 0..40 {
            update(&mut a, Action::SettingsAdjust(1));
            seen.push(a.max_width);
        }
        assert!(seen.contains(&0), "it reaches the whole window: {seen:?}");
        let whole = seen.iter().position(|&w| w == 0).unwrap();
        assert_eq!(seen[whole + 1], crate::config::MIN_MEASURE, "{seen:?}");
        assert!(
            seen[whole + 2] > seen[whole + 1],
            "and climbs again: {seen:?}"
        );
        // "Wider", by its own keys, stops at the whole window.
        a.max_width = 0;
        update(&mut a, Action::SettingsAdjust(2));
        assert_eq!(a.max_width, 0);
        // Narrower, by its own key, still stops at the narrowest.
        a.max_width = crate::config::MIN_MEASURE;
        update(&mut a, Action::SettingsAdjust(-1));
        assert_eq!(a.max_width, crate::config::MIN_MEASURE);
    }

    #[test]
    fn the_settings_pane_shows_values_and_saves_what_it_changes() {
        let cfg = tempfile::tempdir().unwrap();
        let mut a = App::new("t.md".into(), Document::parse("# h\n\nbody"), 120, 30);
        a.config_dir = Some(cfg.path().to_path_buf());

        update(&mut a, Action::SettingsToggle);
        assert_eq!(a.settings, Some(0), "opens on the first row");

        let rows = settings_rows(&a);
        assert_eq!(rows[0].key, Setting::Theme);
        assert!(
            rows.iter().any(|r| r.key == Setting::OutlineMargin),
            "the margin outline had no key at all; the pane is its only way in"
        );

        // Walk to the hint row and turn it off. The value shown must follow.
        let at = rows.iter().position(|r| r.key == Setting::Hints).unwrap();
        update(&mut a, Action::SettingsMove(i32::try_from(at).unwrap()));
        let before = a.hints;
        update(&mut a, Action::SettingsAdjust(1));
        assert_eq!(a.hints, !before, "the setting flipped");
        assert_eq!(
            settings_rows(&a)[at].value,
            if a.hints { "on" } else { "off" },
            "and the row says so"
        );
        assert_eq!(
            crate::config::load_hints_in(cfg.path()),
            Some(a.hints),
            "and it is on disk"
        );

        // Clicking a row selects AND changes it, in one gesture.
        let m = rows
            .iter()
            .position(|r| r.key == Setting::OutlineMargin)
            .unwrap();
        let margin = a.outline_margin;
        update(&mut a, Action::SettingsPickAt(u32::try_from(m).unwrap()));
        assert_eq!(a.settings, Some(m), "the click moved the highlight");
        assert_eq!(a.outline_margin, !margin, "and changed the setting");

        update(&mut a, Action::SettingsToggle);
        assert_eq!(a.settings, None, "and it closes");
    }

    /// **The built-in first document opens with no file behind it.**
    #[test]
    fn the_welcome_document_is_pathless_like_a_pipe() {
        let mut a = App::new_home(std::path::PathBuf::from("/root"), vec![], 80, 24);
        update(&mut a, Action::WelcomeOpen);

        assert!(!a.is_home(), "it opened the reader");
        assert_eq!(a.file, None, "nothing on disk, so nothing to persist");
        assert!(a.home_stash.is_some(), "and q comes back to the file list");
        assert!(
            a.doc.text.contains("carrel"),
            "the built-in document actually parsed"
        );
        assert!(a.has_headings, "so the outline and heading bar work on it");
    }

    /// **Failures say what went wrong, not what errno went wrong.**
    #[test]
    fn an_open_failure_is_explained_in_words_a_reader_can_act_on() {
        use std::io::{Error, ErrorKind};

        let no = Error::new(
            ErrorKind::NotFound,
            "No such file or directory (os error 2)",
        );
        assert_eq!(open_failure_reason(&no), "there is no such file");
        assert_eq!(
            explain_open_error(Path::new("/tmp/plan.md"), &no),
            "carrel: /tmp/plan.md: there is no such file",
            "no errno tail, which tells a reader nothing"
        );

        // `read_to_string` on a binary. Saying carrel reads TEXT is the
        // whole of what the reader needs.
        let bin = Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8");
        assert!(
            open_failure_reason(&bin).contains("not text"),
            "got {:?}",
            open_failure_reason(&bin)
        );

        // An error carrel has no better words for keeps the original.
        let odd = Error::other("something specific and rare");
        assert_eq!(open_failure_reason(&odd), "something specific and rare");
    }

    /// **A file that is not markdown is read anyway, and says so.**
    ///
    /// Carrel never checked the extension, so `notes.txt` opened silently
    /// while the home screen — which lists only `.md`/`.markdown` — behaved
    /// as though it did not exist.
    #[test]
    fn reading_a_non_markdown_file_says_that_is_what_it_is_doing() {
        assert_eq!(
            non_markdown_note(Path::new("/x/notes.txt")).as_deref(),
            Some("reading this .txt file as markdown")
        );
        assert_eq!(
            non_markdown_note(Path::new("/x/Notes.TXT")).as_deref(),
            Some("reading this .txt file as markdown"),
            "the extension is matched case-insensitively"
        );
        // Quiet for everything a reader would expect to just work.
        for quiet in ["a.md", "a.markdown", "a.diff", "a.patch"] {
            assert_eq!(non_markdown_note(Path::new(quiet)), None, "{quiet}");
        }
        // And quiet for a file with no extension at all — README, CHANGELOG.
        assert_eq!(non_markdown_note(Path::new("/x/README")), None);
    }

    /// **The measure, stepped — the closest honest thing to a zoom.**
    ///
    /// A terminal's font belongs to the emulator, so carrel cannot zoom.
    /// What it CAN change is the column count prose wraps at, which is the
    /// thing the reader actually wants when they reach for `+`.
    #[test]
    fn stepping_the_measure_widens_narrows_and_stops_at_the_floor() {
        let cfg = tempfile::tempdir().unwrap();
        let mut a = App::new("t.md".into(), Document::parse("body"), 200, 20);
        a.config_dir = Some(cfg.path().to_path_buf());
        a.max_width = 90;

        update(&mut a, Action::MeasureStep(-1));
        assert_eq!(a.max_width, 85, "one step narrower");
        assert_eq!(a.note.as_deref(), Some("text width: 85 columns"));
        assert_eq!(
            crate::config::load_max_width_in(cfg.path()),
            Some(85),
            "and it is remembered"
        );

        update(&mut a, Action::MeasureStep(1));
        assert_eq!(a.max_width, 90, "and back again");

        // The floor holds however hard it is pushed.
        for _ in 0..50 {
            update(&mut a, Action::MeasureStep(-1));
        }
        assert_eq!(a.max_width, crate::config::MIN_MEASURE);

        // Widening past the window means OFF, not a measure wider than the
        // screen — which would be a measure that does nothing, silently.
        for _ in 0..80 {
            update(&mut a, Action::MeasureStep(1));
        }
        assert_eq!(a.max_width, 0, "widened off");
        assert_eq!(a.note.as_deref(), Some("text width: the whole window"));
    }

    /// **`PageUp` / `PageDown` move by the list's OWN height.**
    ///
    /// They worked in the reader and were dead on the whole home screen.
    /// The page is derived from `home::list_geometry`, the same function
    /// paint and hit-testing use — keys.rs has no viewport and would have
    /// had to guess a constant.
    #[test]
    fn paging_the_home_list_moves_one_screenful() {
        let entries: Vec<_> = (0..200)
            .map(|i| crate::scan::Entry {
                path: format!("/root/f{i:03}.md").into(),
                mtime: std::time::SystemTime::UNIX_EPOCH,
            })
            .collect();
        let mut a = App::new_home("/root".into(), entries, 80, 24);
        let (_, page) = crate::home::list_geometry(80, 24, a.hints, 0);
        assert!(page > 1, "the fixture has a real page to move");

        update(&mut a, Action::HomePage(1));
        assert_eq!(a.home().unwrap().selected, usize::from(page));
        update(&mut a, Action::HomePage(-1));
        assert_eq!(a.home().unwrap().selected, 0, "and back");
        // It clamps rather than running off the end.
        update(&mut a, Action::HomePage(-1));
        assert_eq!(a.home().unwrap().selected, 0);
    }

    // --- walking the directory tree ---------------------------------------

    /// A real tree, because every one of these transitions checks `is_dir`.
    fn tree() -> (tempfile::TempDir, App) {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("docs/today/current")).unwrap();
        let root = d.path().join("docs/today/current");
        let a = App::new_home(root, vec![], 80, 24);
        (d, a)
    }

    #[test]
    fn the_up_arrow_walks_one_level_and_stops_at_the_top() {
        let (d, mut a) = tree();
        update(&mut a, Action::HomeUp);
        assert_eq!(a.home().unwrap().root, d.path().join("docs/today"));
        update(&mut a, Action::HomeUp);
        assert_eq!(a.home().unwrap().root, d.path().join("docs"));

        // Walk to the filesystem root and press again: a note, not a panic
        // and not a move to nowhere.
        for _ in 0..40 {
            update(&mut a, Action::HomeUp);
        }
        assert_eq!(a.home().unwrap().root, std::path::Path::new("/"));
        update(&mut a, Action::HomeUp);
        assert_eq!(a.home().unwrap().root, std::path::Path::new("/"));
        assert_eq!(
            a.home().unwrap().note.as_deref(),
            Some("already at the top folder")
        );
    }

    #[test]
    fn clicking_a_path_segment_goes_to_that_segment() {
        let (d, mut a) = tree();
        let crumbs = crate::home::crumbs(&a.home().unwrap().root);
        // The one that says `docs`, wherever the temp dir put it.
        let i = crumbs
            .iter()
            .position(|c| c.label == "docs")
            .expect("the path contains docs");
        update(&mut a, Action::HomeCrumb(i));
        assert_eq!(a.home().unwrap().root, d.path().join("docs"));
    }

    #[test]
    fn clicking_the_segment_you_are_in_does_nothing() {
        let (_d, mut a) = tree();
        let before = a.home().unwrap().root.clone();
        let last = crate::home::crumbs(&before).len() - 1;
        // Idle, not Redraw: a rescan here would scroll the list back to the
        // top for a click that asked for nothing.
        assert_eq!(update(&mut a, Action::HomeCrumb(last)), Outcome::Idle);
        assert_eq!(a.home().unwrap().root, before);
        // And an index from a frame that no longer describes this root.
        assert_eq!(update(&mut a, Action::HomeCrumb(99)), Outcome::Idle);
        assert_eq!(a.home().unwrap().root, before);
    }

    #[test]
    fn walking_the_tree_never_rewrites_the_saved_default() {
        let (d, mut a) = tree();
        let cfg = tempfile::tempdir().unwrap();
        a.config_dir = Some(cfg.path().into());
        update(&mut a, Action::HomeUp);
        assert_eq!(a.home().unwrap().root, d.path().join("docs/today"));
        // `d` is how a directory becomes your default. Clicking through a
        // few folders to find something is not that, and a browse that
        // silently changed where `carrel` opens next time would be a nasty
        // surprise.
        assert_eq!(crate::config::load_root_in(cfg.path()), None);
    }

    #[test]
    fn the_home_icon_restores_the_home_screen_when_there_is_one() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.md");
        std::fs::write(&f, "# A\n\nbody\n").unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 80, 24);
        a.open_path(&f).expect("opens");
        assert!(!a.is_home(), "reading now");
        assert_eq!(update(&mut a, Action::GoHome), Outcome::Redraw);
        assert!(a.is_home(), "and back to the list");
        assert!(a.goto_home.is_none(), "no new home screen was needed");
    }

    #[test]
    fn the_home_icon_asks_for_a_new_list_when_the_file_was_opened_directly() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.md");
        std::fs::write(&f, "# A\n\nbody\n").unwrap();
        let mut a = App::new("a.md".into(), Document::parse("# A"), 80, 24);
        a.file = Some(f);
        // `q` quits here — a pager should. The icon must not.
        assert_eq!(update(&mut a, Action::GoHome), Outcome::Redraw);
        assert_eq!(
            a.goto_home.as_deref(),
            Some(d.path()),
            "rooted at the document's own directory"
        );
        assert!(!a.is_home(), "the state layer does no filesystem walk");
    }

    #[test]
    fn a_pathless_document_asks_for_the_working_directory() {
        let mut a = App::new("(stdin)".into(), Document::parse("# A"), 80, 24);
        update(&mut a, Action::GoHome);
        assert_eq!(
            a.goto_home.as_deref(),
            Some(std::path::Path::new(".")),
            "never the empty path, which `Path::parent` hands back for a bare name"
        );
    }

    // --- menus ------------------------------------------------------------

    fn menu_app() -> App {
        App::new(
            "t.md".into(),
            Document::parse("# Head\n\nbody text here\n"),
            60,
            20,
        )
    }

    fn open_global(a: &mut App) {
        update(
            a,
            Action::MenuOpen {
                at: (10, 5),
                byte: None,
            },
        );
    }

    /// A menu that fits above the status row and the hint row stays above
    /// them, wherever it was opened: from the scrollbar half-way down, the
    /// global menu's last row and border were drawn over both.
    #[test]
    fn a_menu_that_fits_above_the_chrome_stays_above_it() {
        let mut a = App::new("t.md".into(), Document::parse("# Head\n\nbody\n"), 100, 30);
        for at in [(99, 10), (10, 29), (10, 28), (50, 0)] {
            update(&mut a, Action::MenuOpen { at, byte: None });
            let m = a.menu.as_ref().expect("a menu is open");
            let rows = a.menu_rows();
            let z = m.zone(a.cols, rows);
            assert!(usize::from(z.h) == m.items.len() + 2, "whole: {z:?}");
            assert!(z.y + z.h <= 28, "{at:?}: {z:?} runs into the status row");
            update(&mut a, Action::MenuClose);
        }
        // A window too short to hold it above the chrome gives it the frame,
        // as before: a menu that scrolls more is worse than a covered row.
        a.on_resize(100, 12);
        update(
            &mut a,
            Action::MenuOpen {
                at: (10, 3),
                byte: None,
            },
        );
        assert_eq!(a.menu_rows(), 12);
    }

    fn menu_row(a: &App, label: &str) -> u32 {
        u32::try_from(
            a.menu
                .as_ref()
                .expect("a menu is open")
                .items
                .iter()
                .position(|it| it.label == label)
                .unwrap_or_else(|| panic!("no row named {label:?}")),
        )
        .unwrap()
    }

    #[test]
    fn a_menu_owns_the_keyboard_while_it_is_up() {
        let mut a = menu_app();
        let before = a.view.scroll_row;
        open_global(&mut a);
        // Every reader action is inert: the document must not move under a
        // menu the reader is reading.
        for action in [
            Action::Scroll(crate::action::Span::Page, 1),
            Action::GoToEnd,
            Action::HintsToggle,
        ] {
            assert_eq!(update(&mut a, action), Outcome::Idle, "{action:?}");
        }
        assert_eq!(a.view.scroll_row, before);
        assert!(a.hints, "the lamp never switched");
        // A pane's opener is not acted on UNDER the menu: it replaces it.
        assert_eq!(update(&mut a, Action::InfoToggle), Outcome::Redraw);
        assert!(a.menu.is_none() && a.info, "the card replaced the menu");
    }

    #[test]
    fn choosing_a_row_runs_its_action_and_closes() {
        let mut a = menu_app();
        open_global(&mut a);
        let i = menu_row(&a, "Document info");
        assert_eq!(update(&mut a, Action::MenuPick(i)), Outcome::Redraw);
        assert!(a.info, "the row did what the key does");
        assert!(a.menu.is_none(), "and the menu got out of the way");
    }

    #[test]
    fn a_greyed_row_and_a_gap_are_both_inert() {
        let mut a = menu_app();
        open_global(&mut a);
        let items = a.menu.as_ref().unwrap().items.clone();
        let gap = items.iter().position(|it| it.action.is_none()).unwrap();
        let grey = items
            .iter()
            .position(|it| it.action.is_some() && !it.enabled)
            .expect("Follow the end is greyed on a static document");
        for i in [gap, grey, items.len() + 5] {
            assert_eq!(update(&mut a, Action::MenuPick(i as u32)), Outcome::Idle);
            assert!(a.menu.is_some(), "and the menu stays open for row {i}");
        }
    }

    #[test]
    fn enter_chooses_nothing_until_something_is_lit() {
        let mut a = menu_app();
        open_global(&mut a);
        assert_eq!(update(&mut a, Action::MenuChoose), Outcome::Idle);
        assert!(
            a.menu.is_some(),
            "nothing was selected, so nothing happened"
        );
        update(&mut a, Action::MenuMove(1));
        assert_eq!(update(&mut a, Action::MenuChoose), Outcome::Redraw);
        assert!(a.menu.is_none());
    }

    #[test]
    fn an_unchanged_hover_asks_for_no_repaint() {
        let mut a = menu_app();
        open_global(&mut a);
        let i = u32::try_from(
            a.menu
                .as_ref()
                .unwrap()
                .items
                .iter()
                .position(crate::menu::Item::pickable)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(update(&mut a, Action::MenuHover(i)), Outcome::Redraw);
        assert_eq!(
            update(&mut a, Action::MenuHover(i)),
            Outcome::Idle,
            "moving the pointer inside one row must not repaint the screen"
        );
        // And off every row: the light goes out, which IS a change.
        let gap = u32::try_from(
            a.menu
                .as_ref()
                .unwrap()
                .items
                .iter()
                .position(|it| it.action.is_none())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(update(&mut a, Action::MenuHover(gap)), Outcome::Redraw);
        assert_eq!(a.menu.as_ref().unwrap().selected, None);
    }

    #[test]
    fn opening_a_context_menu_aims_at_what_the_pointer_was_on() {
        let src = "see [it](notes.md)\n\n```rust\nlet x = 1;\n```\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 60, 20);
        let text = a.doc.text.clone();
        let at = |n: &str| u32::try_from(text.find(n).expect(n)).unwrap();

        let link = at("it");
        update(
            &mut a,
            Action::MenuOpen {
                at: (0, 0),
                byte: Some(link),
            },
        );
        assert_eq!(
            a.selected_link.map(|l| l.0),
            Some(0),
            "the status bar names the link the menu is about"
        );
        update(&mut a, Action::MenuClose);

        let code = at("let x");
        update(
            &mut a,
            Action::MenuOpen {
                at: (0, 0),
                byte: Some(code),
            },
        );
        let focused = a.code_focus.expect("the block under the pointer");
        assert!(
            a.doc.node_for_block(focused).doc.contains(&code),
            "`Copy code block` would copy the one that was clicked"
        );
    }

    #[test]
    fn the_theme_leaves_through_the_outbox_so_a_menu_row_can_cycle_it() {
        let mut a = menu_app();
        assert_eq!(update(&mut a, Action::ThemeCycle), Outcome::Redraw);
        assert!(
            a.theme_cycle,
            "the loop drains this and changes the palette"
        );
        a.theme_cycle = false;
        // And through a menu row, which is the reason it is routed at all.
        open_global(&mut a);
        let i = menu_row(&a, "Themes");
        update(&mut a, Action::MenuPick(i));
        assert!(a.theme_cycle);
    }

    #[test]
    fn copy_link_puts_a_local_path_on_the_clipboard() {
        let mut a = App::new(
            "t.md".into(),
            Document::parse("see [it](notes/other.md)"),
            60,
            20,
        );
        assert_eq!(
            update(&mut a, Action::LinkCopy),
            Outcome::Idle,
            "no link yet"
        );
        update(&mut a, Action::LinkStep(1));
        assert_eq!(update(&mut a, Action::LinkCopy), Outcome::Redraw);
        assert_eq!(a.clipboard.as_deref(), Some("notes/other.md"));
        assert!(a.file.is_none(), "copying a local link does NOT follow it");
    }

    #[test]
    fn scrolling_moves_the_view_and_asks_for_a_redraw() {
        let mut a = app();
        assert_eq!(
            update(&mut a, Action::Scroll(Span::Line, 2)),
            Outcome::Redraw
        );
        assert_eq!(a.view.scroll_row, 2);
    }

    #[test]
    fn go_to_end_lands_on_the_last_screenful() {
        let mut a = app();
        update(&mut a, Action::GoToEnd);
        assert_eq!(a.view.scroll_row, a.layout.max_scroll(a.text_h()));
    }

    #[test]
    fn quit_reports_quit() {
        let mut a = app();
        assert_eq!(update(&mut a, Action::Quit), Outcome::Quit);
    }

    #[test]
    fn opening_search_enters_search_mode_and_remembers_where_we_were() {
        let mut a = app();
        update(&mut a, Action::Scroll(Span::Line, 2));
        let before = a.view.anchor;
        update(&mut a, Action::SearchOpen(Direction::Forward));
        assert!(a.searching());
        match &a.mode {
            Mode::Search { saved, .. } => assert_eq!(*saved, before),
            Mode::Normal => panic!("expected search mode"),
        }
    }

    #[test]
    fn search_runs_incrementally_on_every_keystroke() {
        let mut a = app();
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('a')));
        let after_a = a.matches.as_ref().expect("matches after one char").len();
        assert!(after_a > 0);
        update(&mut a, Action::SearchKey(SearchKey::Char('l')));
        let after_al = a.matches.as_ref().unwrap().len();
        assert!(after_al < after_a, "a longer needle must not match more");
    }

    #[test]
    fn cancelling_a_search_discards_matches_and_restores_the_position() {
        let mut a = app();
        update(&mut a, Action::Scroll(Span::Line, 2));
        let before = a.view.anchor;
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('t')));
        update(&mut a, Action::SearchKey(SearchKey::Cancel));
        assert!(a.matches.is_none());
        assert!(!a.searching());
        assert_eq!(a.view.anchor, before);
    }

    #[test]
    fn accepting_a_search_keeps_the_matches() {
        let mut a = app();
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('a')));
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        assert!(!a.searching());
        assert!(a.matches.is_some());
    }

    #[test]
    fn a_short_document_says_nothing_about_time() {
        let a = app();
        assert_eq!(
            a.minutes_left(),
            None,
            "under a minute, or nothing to scroll: stay quiet"
        );
    }

    #[test]
    fn a_long_document_estimates_and_counts_down_as_you_read() {
        // 4,000 words at 200 wpm is about twenty minutes.
        let body = "word ".repeat(4_000);
        let mut a = App::new("t.md".into(), Document::parse(&body), 80, 24);
        a.on_resize(80, 24);
        assert_eq!(a.words, 4_000);
        let start = a.minutes_left().expect("a long document has time left");
        assert!(
            (18..=22).contains(&start),
            "expected about 20 minutes, got {start}"
        );

        update(&mut a, Action::GoToEnd);
        assert_eq!(a.minutes_left(), None, "at the end there is nothing left");
    }

    #[test]
    fn the_estimate_is_derived_from_the_same_scroll_the_percentage_uses() {
        let body = "word ".repeat(4_000);
        let mut a = App::new("t.md".into(), Document::parse(&body), 80, 24);
        a.on_resize(80, 24);
        let before = a.minutes_left().unwrap();
        update(&mut a, Action::Scroll(Span::Page, 5));
        let after = a.minutes_left().unwrap();
        assert!(after < before, "scrolling forward must reduce the estimate");
    }

    #[test]
    fn esc_clears_the_highlights_left_by_an_accepted_search() {
        // Reported 2026-08-16: search, press Enter, then Esc — and the
        // highlights stay on screen with no way to clear them but running
        // another search. `Dismiss` cleared the selection and the link and
        // never touched `matches`.
        let mut a = app();
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('a')));
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        assert!(a.matches.is_some(), "precondition: a search landed");

        update(&mut a, Action::Dismiss);
        assert!(a.matches.is_none(), "Esc must clear the search highlights");
    }

    #[test]
    fn esc_after_a_search_does_not_yank_the_view_back() {
        // The difference from cancelling mid-typing: accepting a search MOVED
        // you somewhere on purpose. Clearing the highlights afterwards must
        // not undo that navigation — only `SearchKey::Cancel` restores.
        let mut a = app();
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('a')));
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        let landed = a.view.anchor;
        let row = a.view.scroll_row;

        update(&mut a, Action::Dismiss);
        assert_eq!(a.view.anchor, landed, "Esc must not move the reader");
        assert_eq!(a.view.scroll_row, row);
    }

    #[test]
    fn esc_with_nothing_to_clear_is_harmless() {
        let mut a = app();
        let row = a.view.scroll_row;
        assert_eq!(update(&mut a, Action::Dismiss), Outcome::Redraw);
        assert!(a.matches.is_none());
        assert_eq!(a.view.scroll_row, row);
    }

    #[test]
    fn match_step_wraps_around_and_sets_the_current_index() {
        let mut a = app();
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('a')));
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        let n = a.matches.as_ref().unwrap().len();
        assert_eq!(
            a.matches.as_ref().unwrap().current,
            Some(0),
            "accept lands on the first"
        );
        update(&mut a, Action::MatchStep(i32::try_from(n).unwrap()));
        assert_eq!(a.matches.as_ref().unwrap().current, Some(0), "wraps");
    }

    #[test]
    fn recenter_is_a_no_op_without_a_current_match() {
        let mut a = app();
        let before = a.view.scroll_row;
        assert_eq!(
            update(&mut a, Action::Recenter(Where::Middle)),
            Outcome::Idle
        );
        assert_eq!(a.view.scroll_row, before);
    }

    #[test]
    fn resize_rebuilds_layout_and_keeps_the_anchor() {
        let mut a = app();
        update(&mut a, Action::Scroll(Span::Line, 3));
        let before = a.view.anchor;
        a.on_resize(40, 6);
        assert_eq!(a.layout.width(), a.text_w());
        assert_eq!(a.view.anchor, before);
    }

    #[test]
    fn t_toggles_tables_between_cards_and_columns_and_says_so() {
        let wide = "| name | description |\n|---|---|\n\
                    | alpha | a value easily long enough to overflow |\n";
        let mut a = App::new("t.md".into(), Document::parse(wide), 30, 10);
        let h_cards = a.layout.height(BlockIdx(0));
        update(&mut a, Action::TableToggle);
        assert!(a.wrap_tables);
        assert_eq!(a.note.as_deref(), Some("tables: columns"));
        assert_ne!(a.layout.height(BlockIdx(0)), h_cards, "relayout happened");
        update(&mut a, Action::TableToggle);
        assert!(!a.wrap_tables);
        assert_eq!(a.note.as_deref(), Some("tables: cards"));
        assert_eq!(a.layout.height(BlockIdx(0)), h_cards);
    }

    #[test]
    fn a_resize_across_the_card_threshold_keeps_the_anchor_row_visible() {
        // The teeth of the property: after flipping modes via resize, the top
        // visible row still contains the anchor (StableViewport, spec §3).
        // Mirrors `top_visible_row` in `tests/resize.rs`, adapted to the real
        // accessors (`on_resize`, `view.scroll_row` as a field, `Action::Scroll`
        // taking a `Span`).
        let wide = "before paragraph\n\n| name | description |\n|---|---|\n\
                    | alpha | long enough value to overflow narrow widths |\n\
                    | beta | second row value also fairly long here |\n\n\
                    after paragraph\n";
        let mut a = App::new("t.md".into(), Document::parse(wide), 80, 8);
        update(&mut a, Action::Scroll(Span::Line, 3)); // land inside the table
        let anchor = a.view.anchor;
        a.on_resize(34, 8); // crosses the threshold: aligned -> cards
        let b = a.layout.block_at_row(a.view.scroll_row);
        let mut rows = Vec::new();
        a.layout.rows_for(&a.doc, b, &mut rows);
        let sub = (a.view.scroll_row - a.layout.row_start(b)) as usize;
        let r = &rows[sub];
        assert!(
            r.doc.start <= anchor && (anchor < r.doc.end || r.doc.is_empty()),
            "top row {r:?} must contain anchor {anchor}"
        );
    }

    #[test]
    fn the_home_screen_opens_the_selected_file_into_the_reader() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.md");
        std::fs::write(&f, "# hello\n\nbody text").unwrap();

        let cached = vec![Entry {
            path: f.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 40, 10);
        assert!(a.is_home());

        assert_eq!(update(&mut a, Action::HomeOpen), Outcome::Redraw);
        assert!(!a.is_home(), "must be in the reader now");
        assert!(a.doc.text.contains("hello"), "{}", a.doc.text);
        assert_eq!(a.path, "x.md");
    }

    #[test]
    fn opening_with_nothing_selected_stays_on_the_home_screen() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        assert_eq!(update(&mut a, Action::HomeOpen), Outcome::Idle);
        assert!(a.is_home());
    }

    #[test]
    fn opening_a_file_that_vanished_keeps_you_on_the_home_screen_with_a_note() {
        let mut a = App::new_home(
            "/tmp".into(),
            vec![Entry {
                path: PathBuf::from("/nonexistent/gone.md"),
                mtime: std::time::SystemTime::UNIX_EPOCH,
            }],
            40,
            10,
        );
        assert_eq!(update(&mut a, Action::HomeOpen), Outcome::Redraw);
        assert!(a.is_home(), "must not drop into an empty reader");
        assert!(a.home().unwrap().note.is_some());
    }

    #[test]
    fn escape_clears_a_filter_before_it_changes_mode() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        update(&mut a, Action::HomeFilterMode);
        update(&mut a, Action::HomeKey(SearchKey::Char('x')));
        update(&mut a, Action::HomeKey(SearchKey::Cancel));
        let h = a.home().unwrap();
        assert!(h.filter.is_empty(), "first Esc clears the filter");
        assert_eq!(h.mode, HomeMode::Filter, "and stays in filter mode");

        update(&mut a, Action::HomeKey(SearchKey::Cancel));
        assert_eq!(
            a.home().unwrap().mode,
            HomeMode::Normal,
            "second Esc leaves"
        );
    }

    #[test]
    fn a_note_lands_on_the_status_bar_of_the_screen_the_user_is_looking_at() {
        // The theme name was invisible when cycling on the home screen: the
        // note went to App::note, but the home status bar paints Home::note.
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        a.set_note("theme: nord".into());
        assert_eq!(a.home().unwrap().note.as_deref(), Some("theme: nord"));
        assert_eq!(a.note, None, "not on the reader's bar");

        let mut r = App::new("t.md".into(), Document::parse("x"), 40, 10);
        r.set_note("theme: nord".into());
        assert_eq!(r.note.as_deref(), Some("theme: nord"));
    }

    #[test]
    fn cycling_past_the_last_match_says_the_search_wrapped() {
        let mut a = App::new("t.md".into(), Document::parse("x a x a x"), 40, 6);
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('a')));
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        update(&mut a, Action::MatchStep(1)); // -> 2 of 2
        assert_eq!(a.note, None, "no note mid-cycle");
        update(&mut a, Action::MatchStep(1)); // -> 1 of 2, wrapped
        assert_eq!(a.note.as_deref(), Some("wrapped round to the start"));
        update(&mut a, Action::MatchStep(-1)); // back to 2 of 2, wrapped again
        assert_eq!(a.note.as_deref(), Some("wrapped round to the end"));
    }

    #[test]
    fn following_a_fragment_link_jumps_to_its_heading_and_back_returns() {
        let src = "[go](#target-section)\n\n# Filler\n\npara\n\npara\n\npara\n\n# Target Section\n\nthe destination\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 40, 6);
        a.file = Some(PathBuf::from("/tmp/t.md"));
        update(&mut a, Action::LinkStep(1));
        assert!(a.selected_link.is_some());
        update(&mut a, Action::LinkFollow);

        let at = a.doc.fragment_target("target-section").unwrap();
        let block = a.doc.block_at_doc(carrel_core::DocByte(at));
        assert_eq!(
            a.view.scroll_row,
            a.layout.row_start(block),
            "the heading's row is the top of the view"
        );
        update(&mut a, Action::Back);
        assert_eq!(a.view.scroll_row, 0, "Back returns to where you were");
    }

    #[test]
    fn an_unknown_fragment_says_so_instead_of_jumping() {
        let src = "[go](#nowhere)\n\nbody\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 40, 6);
        a.file = Some(PathBuf::from("/tmp/t.md"));
        update(&mut a, Action::LinkStep(1));
        update(&mut a, Action::LinkFollow);
        assert_eq!(a.view.scroll_row, 0);
        assert!(
            a.note.as_deref().is_some_and(|n| n.contains("nowhere")),
            "{:?}",
            a.note
        );
    }

    #[test]
    fn reader_actions_are_ignored_on_the_home_screen() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        assert_eq!(update(&mut a, Action::Scroll(Span::Line, 1)), Outcome::Idle);
        assert!(a.is_home());
    }

    #[test]
    fn image_dimensions_arriving_is_just_another_reflow() {
        let src = "alpha beta gamma delta epsilon zeta\n\n![pic](p.png)\n\nomega psi chi phi\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 20, 6);
        update(&mut a, Action::Scroll(Span::Line, 2));
        let anchor = a.view.anchor;
        let before = a.layout.total_rows();

        // Pixels arrive: 100×200 px at the default (8,16) font.
        a.image_dims.insert(BlockIdx(1), (100, 200));
        a.relayout();

        assert_eq!(a.view.anchor, anchor, "the anchor is the authority");
        assert_ne!(a.layout.total_rows(), before, "the image grew the document");
        assert!(a.layout.height(BlockIdx(1)) > 1);
    }

    #[test]
    fn reopening_a_file_resumes_where_you_left_off() {
        let d = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let f = d.path().join("long.md");
        std::fs::write(&f, SRC).unwrap();

        let cached = vec![Entry {
            path: f.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached.clone(), 20, 6);
        a.state_dir = Some(state.path().to_path_buf());
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::Scroll(Span::Line, 3));
        let anchor = a.view.anchor;
        assert!(anchor > 0, "the doc must actually scroll");
        assert_eq!(update(&mut a, Action::Quit), Outcome::Quit);

        let mut b = App::new_home(d.path().into(), cached, 20, 6);
        b.state_dir = Some(state.path().to_path_buf());
        update(&mut b, Action::HomeOpen);
        assert_eq!(b.view.anchor, anchor, "silent resume");
        assert_eq!(
            b.note.as_deref(),
            Some("resumed where you left off · Home for the top")
        );
    }

    /// The position goes to disk as a source place (`state::Place`), and
    /// comes back to the same display byte — including partway down a
    /// paragraph whose smart quotes make its provenance one rewritten run,
    /// where a bare source byte would resume at the paragraph's top.
    #[test]
    fn a_resume_inside_a_rewritten_paragraph_lands_on_the_same_row() {
        let d = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let f = d.path().join("quotes.md");
        let para = "He said \"this\" and 'that' -- and then --- the end. ".repeat(12);
        std::fs::write(&f, format!("# Head\n\n{para}\n\n{para}\n")).unwrap();
        let cached = vec![Entry {
            path: f.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached.clone(), 30, 8);
        a.state_dir = Some(state.path().to_path_buf());
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::Scroll(Span::Line, 7));
        let (anchor, row) = (a.view.anchor, a.view.scroll_row);
        let para_start = a
            .doc
            .node_for_block(a.doc.block_at_doc(DocByte(anchor)))
            .doc
            .start;
        assert!(anchor > para_start, "the fixture must stop mid-paragraph");
        update(&mut a, Action::Quit);
        let on_disk = std::fs::read_to_string(state.path().join("positions")).unwrap();
        assert!(
            on_disk.starts_with('s'),
            "saved as a source place: {on_disk:?}"
        );

        let mut b = App::new_home(d.path().into(), cached, 30, 8);
        b.state_dir = Some(state.path().to_path_buf());
        update(&mut b, Action::HomeOpen);
        assert_eq!((b.view.anchor, b.view.scroll_row), (anchor, row));
    }

    /// A reading position and bookmarks written by carrel 2026.10.21 or
    /// earlier — a bare display byte — still resume, and a mark that no
    /// longer falls on a block's first byte (the file changed, or the core
    /// flattens it differently now) snaps to the start of its block, where
    /// the margin paints it and `m` can find it to clear.
    #[test]
    fn an_older_carrels_positions_and_bookmarks_still_load() {
        let d = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let f = d.path().join("old.md");
        std::fs::write(&f, SRC).unwrap();
        let doc = Document::parse(SRC);
        let para = doc.node_for_block(BlockIdx(1)).doc.clone();
        let two = doc.node_for_block(BlockIdx(3)).doc.start;
        crate::state::save_position_in(
            state.path(),
            &f,
            Some(crate::state::Place::Legacy(two)),
            0,
            0,
        )
        .unwrap();
        crate::state::save_marks_in(
            state.path(),
            &f,
            &[
                crate::state::Place::Legacy(para.start + 1),
                crate::state::Place::Legacy(two),
            ],
        )
        .unwrap();
        let cached = vec![Entry {
            path: f.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 20, 6);
        a.state_dir = Some(state.path().to_path_buf());
        update(&mut a, Action::HomeOpen);
        assert_eq!(a.view.anchor, two);
        assert_eq!(a.marks, vec![para.start, two]);
        // And they go back out in the new spelling.
        update(&mut a, Action::MarkToggle);
        let text = std::fs::read_to_string(state.path().join("bookmarks")).unwrap();
        assert!(!text.contains("\t5") && text.contains("\ts"), "{text:?}");
    }

    #[test]
    fn a_position_at_the_top_is_not_saved_and_clears_a_stale_one() {
        let d = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let f = d.path().join("doc.md");
        std::fs::write(&f, SRC).unwrap();
        crate::state::save_position_in(
            state.path(),
            &f,
            Some(crate::state::Place::Legacy(7)),
            0,
            0,
        )
        .unwrap();

        let cached = vec![Entry {
            path: f.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 20, 6);
        a.state_dir = Some(state.path().to_path_buf());
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::GoToStart); // read it, go back to the top
        update(&mut a, Action::Quit);
        assert_eq!(
            crate::state::load_position_in(state.path(), &f),
            None,
            "top of file means no entry"
        );
    }

    #[test]
    fn a_saved_position_past_a_shrunken_file_clamps_instead_of_panicking() {
        let d = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let f = d.path().join("doc.md");
        std::fs::write(&f, "tiny\n").unwrap();
        crate::state::save_position_in(
            state.path(),
            &f,
            Some(crate::state::Place::Legacy(10_000)),
            0,
            0,
        )
        .unwrap();

        let cached = vec![Entry {
            path: f.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 20, 6);
        a.state_dir = Some(state.path().to_path_buf());
        update(&mut a, Action::HomeOpen);
        assert!((a.view.anchor as usize) < a.doc.text.len().max(1));
    }

    #[test]
    fn without_a_state_dir_nothing_is_persisted() {
        // Every constructor defaults to None — the tests/home.rs lesson.
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("doc.md");
        std::fs::write(&f, SRC).unwrap();
        let cached = vec![Entry {
            path: f.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 20, 6);
        assert_eq!(a.state_dir, None);
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::Scroll(Span::Line, 3));
        update(&mut a, Action::Quit); // must not create any file anywhere
    }

    #[test]
    fn following_a_link_away_saves_the_position_of_the_file_you_left() {
        let d = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let target = d.path().join("target.md");
        std::fs::write(&target, "# target\n\nbody\n").unwrap();
        // The link sits at the BOTTOM: revealing it via Tab re-anchors the
        // view deep into the document, so the position saved on follow is
        // meaningfully nonzero. (A link at the top would re-anchor to 0 and
        // the save would — correctly — clear the entry.)
        let here = d.path().join("here.md");
        std::fs::write(&here, format!("{SRC}\n\n[go](target.md)\n")).unwrap();

        let cached = vec![Entry {
            path: here.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 20, 6);
        a.state_dir = Some(state.path().to_path_buf());
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::LinkStep(1)); // reveal re-anchors mid-document
        let anchor = a.view.anchor;
        assert!(anchor > 0, "revealing the bottom link must scroll");
        update(&mut a, Action::LinkFollow);
        assert_eq!(a.path, "target.md");
        let saved = crate::state::load_position_in(state.path(), &here).expect("saved");
        let doc = Document::parse(&std::fs::read_to_string(&here).unwrap());
        assert_eq!(saved.resolve(&doc), DocByte(anchor));
    }

    #[test]
    fn following_a_wikilink_opens_the_sibling_note() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Reflow Layer.md"), "# reflow\n\ncontent\n").unwrap();
        let here = d.path().join("here.md");
        std::fs::write(&here, "see [[Reflow Layer]] for details\n").unwrap();

        let cached = vec![Entry {
            path: here.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 40, 10);
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::LinkStep(1));
        update(&mut a, Action::LinkFollow);
        assert_eq!(a.path, "Reflow Layer.md");
        assert!(a.doc.text.contains("content"));
        update(&mut a, Action::Back);
        assert_eq!(a.path, "here.md", "history works for wikilinks too");
    }

    #[test]
    fn an_unresolved_wikilink_notes_and_stays_put() {
        let d = tempfile::tempdir().unwrap();
        let here = d.path().join("here.md");
        std::fs::write(&here, "see [[No Such Note]]\n").unwrap();
        let cached = vec![Entry {
            path: here.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 40, 10);
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::LinkStep(1));
        update(&mut a, Action::LinkFollow);
        assert_eq!(a.path, "here.md", "did not navigate");
        assert_eq!(
            a.note.as_deref(),
            Some("no document named 'No Such Note' in this folder")
        );
    }

    #[test]
    fn a_wikilink_fragment_jumps_after_opening() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("Note.md"),
            "# Filler\n\npara\n\npara\n\npara\n\n# Target Section\n\ndest\n",
        )
        .unwrap();
        let here = d.path().join("here.md");
        std::fs::write(&here, "see [[Note#Target Section]]\n").unwrap();
        let cached = vec![Entry {
            path: here.clone(),
            mtime: std::time::SystemTime::now(),
        }];
        let mut a = App::new_home(d.path().into(), cached, 40, 6);
        update(&mut a, Action::HomeOpen);
        update(&mut a, Action::LinkStep(1));
        update(&mut a, Action::LinkFollow);
        assert_eq!(a.path, "Note.md");
        let at = a.doc.fragment_target("target-section").unwrap();
        let block = a.doc.block_at_doc(carrel_core::DocByte(at));
        assert_eq!(a.view.scroll_row, a.layout.row_start(block));
    }

    #[test]
    fn help_opens_scrolls_and_closes_without_touching_the_document() {
        let mut a = app();
        update(&mut a, Action::Scroll(Span::Line, 2));
        let (row, anchor) = (a.view.scroll_row, a.view.anchor);

        assert_eq!(update(&mut a, Action::HelpToggle), Outcome::Redraw);
        assert_eq!(a.help, Some(Help::default()));
        update(&mut a, Action::Scroll(Span::Line, 3));
        assert_eq!(
            a.help,
            Some(Help {
                scroll: 3,
                filter: String::new(),
            }),
            "arrows scroll the sheet"
        );
        assert_eq!(a.view.scroll_row, row, "the document did not move");

        update(&mut a, Action::HelpToggle);
        assert_eq!(a.help, None);
        assert_eq!((a.view.scroll_row, a.view.anchor), (row, anchor));
    }

    #[test]
    fn typing_narrows_the_sheet_and_esc_backs_out_in_two_stages() {
        let mut a = app();
        update(&mut a, Action::HelpToggle);
        update(&mut a, Action::HelpKey(SearchKey::Char('f')));
        update(&mut a, Action::HelpKey(SearchKey::Char('o')));
        assert_eq!(
            a.help.as_ref().map(|h| h.filter.as_str()),
            Some("fo"),
            "keystrokes belong to the filter"
        );
        assert_eq!(
            a.help.as_ref().map(|h| h.scroll),
            Some(0),
            "typing restarts at the top"
        );
        update(&mut a, Action::HelpKey(SearchKey::Backspace));
        assert_eq!(a.help.as_ref().map(|h| h.filter.as_str()), Some("f"));
        update(&mut a, Action::HelpKey(SearchKey::Cancel));
        assert!(
            a.help.as_ref().is_some_and(|h| h.filter.is_empty()),
            "first Esc clears the filter, not the sheet"
        );
        update(&mut a, Action::HelpKey(SearchKey::Cancel));
        assert_eq!(a.help, None, "second Esc closes");
    }

    #[test]
    fn q_and_esc_close_help_rather_than_acting_on_the_document() {
        let mut a = app();
        update(&mut a, Action::HelpToggle);
        assert_eq!(
            update(&mut a, Action::CloseFile),
            Outcome::Redraw,
            "q closes help, not the file"
        );
        assert_eq!(a.help, None);
        assert!(!a.is_home(), "still reading");

        update(&mut a, Action::HelpToggle);
        update(&mut a, Action::Dismiss); // Esc
        assert_eq!(a.help, None);
    }

    #[test]
    fn other_keys_are_inert_while_help_is_up() {
        let mut a = app();
        update(&mut a, Action::HelpToggle);
        assert_eq!(update(&mut a, Action::LinkStep(1)), Outcome::Idle);
        assert_eq!(a.selected_link, None);
        // Another pane's opener is not inert: it takes the sheet's place.
        update(&mut a, Action::SearchOpen(Direction::Forward));
        assert!(a.searching() && a.help.is_none());
    }

    #[test]
    fn help_works_on_the_home_screen_too() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        assert_eq!(update(&mut a, Action::HelpToggle), Outcome::Redraw);
        assert_eq!(a.help, Some(Help::default()));
        update(&mut a, Action::HelpToggle);
        assert_eq!(a.help, None);
        assert!(a.is_home());
    }

    #[test]
    fn drag_selection_grows_copies_on_release_and_notes_the_size() {
        let mut a = app();
        // SRC starts "# T\n\nalpha beta…"; heading text "T" is doc 0..1.
        let alpha = a.doc.text.find("alpha").unwrap() as u32;
        update(&mut a, Action::SelectAnchor((alpha, alpha + 1)));
        assert_eq!(a.selection, None, "a press alone selects nothing");
        update(&mut a, Action::SelectDrag((alpha + 4, alpha + 5)));
        assert_eq!(a.selection, Some(alpha..alpha + 5), "grown to the pointer");
        update(&mut a, Action::SelectRelease);
        assert_eq!(a.clipboard.as_deref(), Some("alpha"));
        assert_eq!(a.note.as_deref(), Some("copied 5 characters"));
        assert_eq!(
            a.selection,
            Some(alpha..alpha + 5),
            "still painted after release"
        );
    }

    #[test]
    fn dragging_backwards_selects_the_same_range() {
        let mut a = app();
        let alpha = a.doc.text.find("alpha").unwrap() as u32;
        update(&mut a, Action::SelectAnchor((alpha + 4, alpha + 5)));
        update(&mut a, Action::SelectDrag((alpha, alpha + 1)));
        assert_eq!(a.selection, Some(alpha..alpha + 5));
    }

    #[test]
    fn a_new_press_replaces_the_selection_and_esc_clears_it() {
        let mut a = app();
        let alpha = a.doc.text.find("alpha").unwrap() as u32;
        update(&mut a, Action::SelectAnchor((alpha, alpha + 1)));
        update(&mut a, Action::SelectDrag((alpha + 4, alpha + 5)));
        update(&mut a, Action::SelectRelease);
        update(&mut a, Action::SelectAnchor((alpha, alpha + 1)));
        assert_eq!(a.selection, None, "a new press replaces");
        update(&mut a, Action::Dismiss);
        update(&mut a, Action::SelectAnchor((alpha, alpha + 1)));
        update(&mut a, Action::SelectDrag((alpha + 1, alpha + 2)));
        update(&mut a, Action::Dismiss);
        assert_eq!(a.selection, None, "Esc clears");
    }

    #[test]
    fn double_click_selects_the_word_under_the_pointer() {
        let mut a = app();
        let beta = a.doc.text.find("beta").unwrap() as u32;
        update(&mut a, Action::SelectWord(beta + 2));
        assert_eq!(a.selection, Some(beta..beta + 4));
        update(&mut a, Action::SelectRelease);
        assert_eq!(a.clipboard.as_deref(), Some("beta"));
    }

    /// A word is made of what the reader sees as letters, and an accent
    /// typed as its own character belongs to the letter under it. The word
    /// was walked a `char` at a time, a combining mark is not alphanumeric,
    /// and so `café` spelled e + U+0301 was two words with the accent in
    /// neither: a double click copied `cafe` or `s`.
    #[test]
    fn double_click_takes_the_whole_word_through_a_combining_mark() {
        let src = "un cafe\u{301}s, de\u{301}\u{302}lta et co\u{AD}ope\u{301}rer-la \u{1F469}\u{200D}\u{1F4BB} fin\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 80, 10);
        let text = a.doc.text.clone();
        for word in [
            "cafe\u{301}s",
            "de\u{301}\u{302}lta",
            "co\u{AD}ope\u{301}rer-la",
        ] {
            let start = text.find(word).unwrap();
            // Every byte of the word, the marks' own included, is the word.
            for at in start..start + word.len() {
                update(&mut a, Action::SelectWord(u32::try_from(at).unwrap()));
                let got = a
                    .selection
                    .clone()
                    .map(|r| &text[r.start as usize..r.end as usize]);
                assert_eq!(got, Some(word), "clicked byte {} of {word:?}", at - start);
            }
        }
        // Punctuation and an emoji are still not words.
        for not in [",", "\u{1F469}"] {
            let at = u32::try_from(text.find(not).unwrap()).unwrap();
            update(&mut a, Action::SelectWord(at));
            assert_eq!(a.selection, None, "{not:?}");
        }
        // And a mark with no letter under it is not one either.
        let lone = App::new("t.md".into(), Document::parse("a \u{301} b\n"), 80, 10);
        let at = u32::try_from(lone.doc.text.find('\u{301}').unwrap()).unwrap();
        assert_eq!(word_range_at(&lone.doc.text, at), None);
        // White space is not part of the word before it: a double click on
        // the space after a word, or on a line's end, selected that word.
        for text in ["one two\n", "one\ttwo\n", "one\u{a0}two\n", "one \n"] {
            let gap = u32::try_from(text.find(char::is_whitespace).unwrap()).unwrap();
            assert_eq!(word_range_at(text, gap), None, "{text:?}");
            assert_eq!(word_range_at(text, 0), Some(0..3), "{text:?}");
        }
        let end = u32::try_from("one two\n".len() - 1).unwrap();
        assert_eq!(word_range_at("one two\n", end), None, "the line's end");
    }

    #[test]
    fn triple_click_selects_the_whole_block() {
        let code = "intro\n\n```rust\nfn main() {\n    body();\n}\n```\n";
        let mut a = App::new("t.md".into(), Document::parse(code), 60, 20);
        let body = a.doc.text.find("body").unwrap() as u32;
        update(&mut a, Action::SelectBlock(body));
        update(&mut a, Action::SelectRelease);
        let copied = a.clipboard.as_deref().unwrap();
        assert!(copied.contains("fn main()"), "{copied:?}");
        assert!(copied.contains("body();"));
        assert!(!copied.contains("intro"), "only the code block");
    }

    /// The frontmatter card's value column is padding in the TEXT, so the
    /// layout, paint, search and the pointer all agree on it — but it is not
    /// what the author wrote, and a paste must be. Every copy of card text
    /// gives the blanks back in their source spelling, tabs included, while
    /// the selection itself stays a doc range.
    #[test]
    fn copying_from_the_frontmatter_card_copies_what_the_author_wrote() {
        let src = "---\ntitle: Edge cases\nlonger_key:\tx\n---\n\nbody\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 60, 20);
        let at = a.doc.text.find("Edge").unwrap() as u32;
        assert!(
            a.doc.text.contains("title:      Edge"),
            "the card is aligned: {:?}",
            a.doc.text
        );
        update(&mut a, Action::SelectBlock(at));
        let sel = a.selection.clone().unwrap();
        update(&mut a, Action::SelectRelease);
        assert_eq!(
            a.clipboard.take().as_deref(),
            Some("title: Edge cases\nlonger_key:\tx\n")
        );
        assert_eq!(a.selection, Some(sel), "the selection is still doc bytes");

        // A drag that starts inside the padding takes no more of it than the
        // author wrote; one across it takes exactly what they wrote.
        let title = a.doc.text.find("title").unwrap() as u32;
        update(&mut a, Action::SelectAnchor((title, title + 1)));
        update(&mut a, Action::SelectDrag((at + 3, at + 4)));
        update(&mut a, Action::SelectRelease);
        assert_eq!(a.clipboard.take().as_deref(), Some("title: Edge"));
        update(&mut a, Action::SelectAnchor((at - 3, at - 2)));
        update(&mut a, Action::SelectDrag((at + 3, at + 4)));
        update(&mut a, Action::SelectRelease);
        assert_eq!(a.clipboard.take().as_deref(), Some(" Edge"));

        // Copy-as-quote goes through the same door.
        update(&mut a, Action::SelectBlock(at));
        update(&mut a, Action::CopyQuote);
        let quote = a.clipboard.take().unwrap();
        assert!(quote.starts_with("> title: Edge cases\n"), "{quote:?}");
    }

    /// Table padding is the opposite decision, and stays it: it has no
    /// source spelling (the source is `|` syntax), and the aligned grid is
    /// the useful paste — wave-B §2 records it.
    #[test]
    fn copying_a_table_still_copies_the_aligned_grid() {
        let src = "| a | b |\n|---|---|\n| longer | x |\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 60, 20);
        let at = a.doc.text.find("longer").unwrap() as u32;
        update(&mut a, Action::SelectBlock(at));
        update(&mut a, Action::SelectRelease);
        let copied = a.clipboard.take().unwrap();
        let block = a.doc.block_text(a.doc.block_at_doc(DocByte(at)));
        assert_eq!(copied, block, "the table copies its display text");
    }

    #[test]
    fn the_selection_survives_a_resize_bit_for_bit() {
        let mut a = app();
        let alpha = a.doc.text.find("alpha").unwrap() as u32;
        update(&mut a, Action::SelectAnchor((alpha, alpha + 1)));
        update(&mut a, Action::SelectDrag((alpha + 4, alpha + 5)));
        let sel = a.selection.clone();
        a.on_resize(11, 6);
        assert_eq!(a.selection, sel, "byte ranges do not reflow");
    }

    #[test]
    fn an_oversize_selection_notes_instead_of_copying() {
        let big = "x".repeat(200_000);
        let mut a = App::new("t.md".into(), Document::parse(&big), 60, 20);
        update(&mut a, Action::SelectBlock(5));
        update(&mut a, Action::SelectRelease);
        assert_eq!(a.clipboard, None);
        assert_eq!(a.note.as_deref(), Some("selection too large to copy"));
    }

    #[test]
    fn selection_actions_are_ignored_on_the_home_screen() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        assert_eq!(update(&mut a, Action::SelectAnchor((0, 1))), Outcome::Idle);
        assert_eq!(update(&mut a, Action::SelectRelease), Outcome::Idle);
        assert_eq!(a.selection, None);
    }

    const HEADINGS: &str = "# One\n\nalpha beta gamma delta epsilon zeta\n\n\
                            ## Two\n\ntext under two here\n\n# Three\n\nmore\n";

    #[test]
    fn o_opens_the_outline_preselecting_the_current_section() {
        let mut a = App::new("t.md".into(), Document::parse(HEADINGS), 30, 6);
        // Scroll until the viewport top sits under "Two".
        let two = a
            .doc
            .text
            .find("## Two")
            .map_or_else(|| a.doc.text.find("Two").unwrap() as u32, |b| b as u32);
        let block = a.doc.block_at_doc(carrel_core::DocByte(two));
        let row = a.layout.row_start(block) + 1;
        update(&mut a, Action::GoToRow(row));
        update(&mut a, Action::OutlineToggle);
        let o = a.outline.as_ref().expect("outline open");
        let heads = a.headings();
        assert_eq!(heads.len(), 3);
        assert_eq!(
            heads[o.selected], block,
            "pre-selected the section being read"
        );
    }

    #[test]
    fn the_outline_filter_narrows_and_enter_jumps_with_history() {
        let mut a = App::new("t.md".into(), Document::parse(HEADINGS), 30, 6);
        update(&mut a, Action::OutlineToggle);
        update(&mut a, Action::OutlineKey(SearchKey::Char('t')));
        update(&mut a, Action::OutlineKey(SearchKey::Char('h')));
        update(&mut a, Action::OutlineKey(SearchKey::Char('r')));
        assert_eq!(a.outline_matches().len(), 1, "only Three matches 'thr'");
        a.file = Some(PathBuf::from("/tmp/t.md"));
        update(&mut a, Action::OutlineJump);
        assert!(a.outline.is_none(), "jump closes the outline");
        let three = a.doc.text.find("Three").unwrap() as u32;
        let block = a.doc.block_at_doc(carrel_core::DocByte(three));
        assert_eq!(a.view.scroll_row, a.layout.row_start(block));
        update(&mut a, Action::Back);
        assert_eq!(a.view.scroll_row, 0, "Ctrl-O returns");
    }

    #[test]
    fn clicking_a_breadcrumb_segment_jumps_with_history() {
        let mut a = App::new("t.md".into(), Document::parse(HEADINGS), 30, 6);
        a.file = Some(PathBuf::from("/tmp/t.md"));
        let two = a
            .doc
            .nodes
            .iter()
            .find(|n| {
                matches!(n.kind, carrel_core::NodeKind::Heading { .. })
                    && &a.doc.text[n.doc.start as usize..n.doc.end as usize] == "Two"
            })
            .map(|n| n.id)
            .expect("a Two heading");
        assert_eq!(update(&mut a, Action::CrumbJump(two)), Outcome::Redraw);
        let at = a.doc.text.find("Two").unwrap() as u32;
        let block = a.doc.block_at_doc(carrel_core::DocByte(at));
        assert_eq!(a.view.scroll_row, a.layout.row_start(block));
        assert_eq!(a.history.len(), 1, "a jump is a link follow in spirit");
        update(&mut a, Action::Back);
        assert_eq!(a.view.scroll_row, 0, "Ctrl-O returns");
    }

    #[test]
    fn a_stale_crumb_id_lands_on_nothing() {
        let mut a = App::new("t.md".into(), Document::parse(HEADINGS), 30, 6);
        assert_eq!(
            update(&mut a, Action::CrumbJump(carrel_core::NodeId(9999))),
            Outcome::Idle,
            "a reload may have reused the number"
        );
        // A real id that is not a heading refuses too: the click painted
        // from a different parse than the one on screen.
        let para = a
            .doc
            .nodes
            .iter()
            .find(|n| !matches!(n.kind, carrel_core::NodeKind::Heading { .. }))
            .map(|n| n.id)
            .expect("a body block");
        assert_eq!(update(&mut a, Action::CrumbJump(para)), Outcome::Idle);
    }

    #[test]
    fn outline_escape_clears_the_filter_before_closing() {
        let mut a = App::new("t.md".into(), Document::parse(HEADINGS), 30, 6);
        update(&mut a, Action::OutlineToggle);
        update(&mut a, Action::OutlineKey(SearchKey::Char('x')));
        update(&mut a, Action::OutlineKey(SearchKey::Cancel));
        assert!(a.outline.as_ref().is_some_and(|o| o.filter.is_empty()));
        update(&mut a, Action::OutlineKey(SearchKey::Cancel));
        assert!(a.outline.is_none(), "second Esc closes");
    }

    #[test]
    fn a_document_without_headings_notes_instead_of_opening() {
        let mut a = App::new("t.md".into(), Document::parse("just prose\n"), 30, 6);
        update(&mut a, Action::OutlineToggle);
        assert!(a.outline.is_none());
        assert_eq!(a.note.as_deref(), Some("no headings in this document"));
    }

    #[test]
    fn the_overlays_are_mutually_exclusive() {
        let mut a = App::new("t.md".into(), Document::parse(HEADINGS), 30, 6);
        update(&mut a, Action::HelpToggle);
        update(&mut a, Action::OutlineToggle);
        assert!(
            a.outline.is_some() && a.help.is_none(),
            "one replaced the other"
        );
        update(&mut a, Action::SearchOpen(Direction::Forward));
        assert!(a.searching() && a.outline.is_none(), "and again");
        assert_eq!(update(&mut a, Action::LinkStep(1)), Outcome::Idle);
    }

    #[test]
    fn outline_move_clamps_to_the_filtered_list() {
        let mut a = App::new("t.md".into(), Document::parse(HEADINGS), 30, 6);
        update(&mut a, Action::OutlineToggle);
        update(&mut a, Action::OutlineMove(100));
        assert_eq!(a.outline.as_ref().unwrap().selected, 2, "clamped to last");
        update(&mut a, Action::OutlineMove(-100));
        assert_eq!(a.outline.as_ref().unwrap().selected, 0);
    }

    #[test]
    fn reload_after_an_append_keeps_the_anchor_bit_for_bit() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("live.md");
        std::fs::write(&f, SRC).unwrap();
        let mut a = App::new("live.md".into(), Document::parse(SRC), 20, 6);
        a.file = Some(f.clone());
        update(&mut a, Action::Scroll(Span::Line, 3));
        let anchor = a.view.anchor;
        let rows = a.layout.total_rows();

        std::fs::write(&f, format!("{SRC}\nappended tail paragraph here\n")).unwrap();
        a.reload().unwrap();
        assert_eq!(a.view.anchor, anchor, "an append moves nothing");
        assert!(a.layout.total_rows() > rows, "the document grew");
        // The note says what the append was, and where to find it.
        assert_eq!(
            a.note.as_deref(),
            Some("reloaded — 1 change · c goes to it")
        );
    }

    /// `forward_rows` as it was first written: each link compared against
    /// every row before it, its label found by a walk of the document, a
    /// missing wikilink resolved with a listing of its own. The oracle.
    fn forward_rows_one_link_at_a_time(app: &App) -> Vec<ForwardRow> {
        let dir = app.doc_dir();
        let index = app
            .home_stash
            .as_deref()
            .map_or(&[][..], |h| h.entries.as_slice());
        let mut rows: Vec<ForwardRow> = Vec::new();
        for (i, link) in app.doc.links.iter().enumerate() {
            let id = LinkId(u32::try_from(i).unwrap_or(u32::MAX));
            if link.starts_with('#') {
                continue;
            }
            let target = if app.doc.is_wikilink(id) {
                app.wiki
                    .get(&id)
                    .cloned()
                    .or_else(|| crate::wiki::resolve(link, &dir, index))
            } else if has_scheme(link) {
                None
            } else {
                let bare = link.split(['#', '?']).next().unwrap_or(link);
                (!bare.is_empty()).then(|| crate::links::resolve_local(&dir, bare))
            };
            if rows
                .iter()
                .any(|r| r.dest.as_str() == link.as_ref() && r.target == target)
            {
                continue;
            }
            // The link's first visible run is its label, when that differs from
            // the destination itself.
            let label = app
                .doc
                .nodes
                .iter()
                .flat_map(|n| n.inlines.iter())
                .find(|inl| inl.link == Some(id))
                .map(|inl| app.doc.text[inl.doc.start as usize..inl.doc.end as usize].to_string())
                .filter(|t| !t.is_empty() && t.as_str() != &**link);
            rows.push(ForwardRow {
                dest: link.to_string(),
                label,
                target,
            });
        }
        rows
    }

    /// The ways a document writes a link, to things that exist beside it
    /// and things that do not.
    const LINK_FORMS: &[&str] = &[
        "[one](one.md)",
        "[again](one.md)",
        "[one](one.md#part)",
        "[](one.md)",
        "[one.md](one.md)",
        "[two](sub/two.md)",
        "[gone](gone.md)",
        "[up](../up.md)",
        "[spaced](has%20space.md)",
        "[site](https://example.com/a)",
        "[site](https://example.com/b)",
        "[top](#top)",
        "[[one]]",
        "[[One]]",
        "[[one|the first]]",
        "[[one#part]]",
        "[[missing]]",
        "[[missing|named]]",
        "[[#top]]",
        "[[far]]",
        "[ref][r1]",
        "[other ref][r2]",
        "<https://example.com/auto>",
        "![pic](pic.png)",
        "**[bold *nested*](one.md)**",
        // The same destination written both ways resolves by two rules.
        "[plain](one)",
        "[plain](missing)",
        "[[https://example.com/a]]",
    ];

    /// A document of the picked links, in a scratch folder that holds some
    /// of what they name, opened as a file there.
    fn linked_app(picks: &[usize], with_index: bool) -> (tempfile::TempDir, App) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("one.md"), "x").unwrap();
        std::fs::write(d.path().join("has space.md"), "x").unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("sub").join("two.md"), "x").unwrap();
        let mut src = String::from("# Top\n\n");
        for (i, &pick) in picks.iter().enumerate() {
            let sep = if i % 3 == 0 { "\n\n" } else { " and " };
            write!(src, "{}{sep}", LINK_FORMS[pick]).unwrap();
        }
        src.push_str("\n\n[r1]: one.md\n[r2]: https://example.com/ref\n");
        let mut a = App::new("doc.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(d.path().join("doc.md"));
        if with_index {
            let far = crate::scan::Entry {
                path: d.path().join("deep").join("Far.md"),
                mtime: std::time::SystemTime::UNIX_EPOCH,
            };
            a.home_stash = Some(Box::new(Home::new(d.path().to_path_buf(), vec![far])));
        }
        a.index_links();
        (d, a)
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(200))]

        /// The forward pane's rows are the same found in one pass or link
        /// by link — same rows, same order, same labels, same targets.
        #[test]
        fn the_forward_rows_are_the_same_found_in_one_pass_or_link_by_link(
            picks in proptest::collection::vec(0..LINK_FORMS.len(), 0..40),
            with_index in proptest::prelude::any::<bool>(),
        ) {
            let (_d, a) = linked_app(&picks, with_index);
            proptest::prop_assert_eq!(forward_rows(&a), forward_rows_one_link_at_a_time(&a));
        }
    }

    /// **The info card asks the disk when it opens, not when it paints.**
    ///
    /// Its local-link count resolves every link, and the card is painted
    /// every frame it is up: in a folder of thousands of notes a page of
    /// missing wikilinks froze the reader for as long as the card was open.
    /// A file that appears while the card is up is counted the next time it
    /// opens — which is how this can tell that painting did not look.
    #[test]
    fn the_info_card_counts_local_links_when_it_opens_not_per_frame() {
        let links = |a: &App| {
            a.info_rows()
                .into_iter()
                .find(|(label, _)| *label == "links")
                .map(|(_, value)| value)
                .unwrap()
        };
        // `one.md`, `sub/two.md` and `[[one]]`; `[[missing]]` is not there.
        let (d, mut a) = linked_app(&[0, 5, 12, 16], false);
        update(&mut a, Action::InfoToggle);
        assert_eq!(links(&a), "3 local · 0 external · 1 unresolved");
        std::fs::write(d.path().join("missing.md"), "x").unwrap();
        assert_eq!(
            links(&a),
            "3 local · 0 external · 1 unresolved",
            "a paint asked the disk"
        );
        update(&mut a, Action::InfoToggle);
        update(&mut a, Action::InfoToggle);
        assert_eq!(
            links(&a),
            "4 local · 0 external",
            "reopened, it looks again"
        );
    }

    /// The links pane and the info card count the same things: one row,
    /// one link. The card counted every `://` destination, repeats and
    /// all, and nothing for a `mailto:` or a wikilink with no note, so the
    /// two disagreed — 23 rows against "9 local · 15 external" — about one
    /// document.
    #[test]
    fn the_info_card_and_the_links_pane_count_the_same_links() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("one.md"), "x").unwrap();
        let src = "[a](https://e.com/x) [again](https://e.com/x) <https://e.com/y> \
                   [m](mailto:a@e.com) [one](one.md) [one too](one.md#top) [gone](gone.md) \
                   [[one]] [[nowhere]] [here](#here)\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 80, 24);
        a.file = Some(d.path().join("t.md"));
        a.resolve_wikilinks();
        update(&mut a, Action::ForwardToggle);
        let rows = a.forward.as_ref().unwrap().rows.len();
        update(&mut a, Action::ForwardToggle);
        update(&mut a, Action::InfoToggle);
        let links = a
            .info_rows()
            .into_iter()
            .find(|(label, _)| *label == "links")
            .map(|(_, value)| value)
            .unwrap();
        // https x (once), https y, mailto; one.md, one.md#top, gone.md and
        // [[one]] can be opened or at least looked for beside the document;
        // [[nowhere]] names no file at all.
        assert_eq!(links, "4 local · 3 external · 1 unresolved");
        assert_eq!(rows, 8, "and the pane lists exactly those");
    }

    /// A wikilink that leads out of the library is not looked for — and so
    /// is not known to be dead, any more than a markdown link out of it is.
    /// It is followed the way that one is: asked about first, then opened.
    /// (For an afternoon it was struck through and said "no document named",
    /// with the note sitting there.) Rooted above it, it resolves.
    #[test]
    fn a_wikilink_out_of_the_library_asks_before_it_is_opened() {
        let d = tempfile::tempdir().unwrap();
        let d = d.path().canonicalize().unwrap();
        std::fs::create_dir_all(d.join("vault")).unwrap();
        std::fs::create_dir_all(d.join("outside")).unwrap();
        std::fs::write(d.join("outside/secret.md"), "# Secret\n").unwrap();
        std::fs::write(d.join("vault/in.md"), "x\n").unwrap();
        let file = d.join("vault/links.md");
        std::fs::write(
            &file,
            "[[../outside/secret]] [[/etc/hostname]] [[in]] [[gone]]\n",
        )
        .unwrap();
        let ids = [LinkId(0), LinkId(1), LinkId(2), LinkId(3)];

        let mut a = App::new_home(d.join("vault"), vec![], 80, 24);
        a.open_path(&file).unwrap();
        assert_eq!(a.wiki.keys().copied().collect::<Vec<_>>(), [ids[2]]);
        assert!(!a.dead_links.contains(&ids[0]) && !a.dead_links.contains(&ids[1]));
        assert!(
            a.dead_links.contains(&ids[3]),
            "a missing note inside IS dead"
        );
        update(&mut a, Action::ForwardToggle);
        let rows = &a.forward.as_ref().unwrap().rows;
        assert_eq!(
            rows.iter().map(|r| r.target.is_some()).collect::<Vec<_>>(),
            [false, false, true, false],
            "the links pane does not look either"
        );
        update(&mut a, Action::ForwardToggle);

        // The first follow asks, naming where it leads; the second opens.
        update(&mut a, Action::LinkOpen(0));
        let note = a.note.clone().unwrap_or_default();
        assert!(note.contains("outside this folder"), "{note}");
        assert!(note.contains("secret.md"), "{note}");
        assert!(a.path.ends_with("links.md"), "nothing opened yet");
        update(&mut a, Action::LinkOpen(0));
        assert!(a.path.ends_with("secret.md"), "{}", a.path);
        update(&mut a, Action::Back);
        // One that is not there asks first all the same: "no such file" at
        // once would say what exists outside the folder.
        update(&mut a, Action::LinkOpen(1));
        let note = a.note.clone().unwrap_or_default();
        assert!(note.contains("outside this folder"), "{note}");
        update(&mut a, Action::LinkOpen(1));
        let note = a.note.clone().unwrap_or_default();
        assert!(note.contains("cannot open"), "{note}");

        let mut a = App::new_home(d.clone(), vec![], 80, 24);
        a.open_path(&file).unwrap();
        assert!(
            a.wiki.contains_key(&ids[0]),
            "inside this library, it is a note"
        );
        assert!(!a.wiki.contains_key(&ids[1]), "an absolute path never is");
    }

    /// A reload under the open card counts the new document's links.
    #[test]
    fn the_info_card_recounts_its_links_when_the_document_reloads() {
        let (_d, mut a) = linked_app(&[0], false);
        update(&mut a, Action::InfoToggle);
        a.reload_from("[one](one.md) and [two](sub/two.md)\n");
        let rows = a.info_rows();
        let links = rows.iter().find(|(label, _)| *label == "links").unwrap();
        assert_eq!(links.1, "2 local · 0 external");
    }

    /// **The forward pane survives a reload that renumbers the links.**
    ///
    /// Resolved wikilinks are kept by link id. The pane re-derived its rows
    /// before the new parse's wikilinks were resolved, so a link added above
    /// the others handed each row the target of the one before it.
    #[test]
    fn the_forward_pane_follows_a_reload_that_adds_a_link_above() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("one.md"), "x").unwrap();
        std::fs::write(d.path().join("two.md"), "x").unwrap();
        let mut a = App::new(
            "doc.md".into(),
            Document::parse("[[one]] [[two]]\n"),
            60,
            20,
        );
        a.file = Some(d.path().join("doc.md"));
        a.index_links();
        update(&mut a, Action::ForwardToggle);
        a.reload_from("[[gone]] [[One]] [[two]]\n");
        let rows: Vec<(String, Option<PathBuf>)> = a
            .forward
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| (r.dest.clone(), r.target.clone()))
            .collect();
        assert_eq!(
            rows,
            [
                ("gone".to_string(), None),
                ("One".to_string(), Some(d.path().join("one.md"))),
                ("two".to_string(), Some(d.path().join("two.md"))),
            ]
        );
    }

    /// **Twenty thousand distinct links open the card and the pane at once.**
    ///
    /// Both compared every link with every row before it and walked the
    /// document for each label, and the card did it twice a frame: minutes
    /// here unoptimized, where this now takes about half a second.
    #[test]
    fn a_page_of_distinct_links_does_not_square_them() {
        let mut src = String::new();
        for i in 0..20_000 {
            writeln!(src, "[l{i}](dir/file{i}.md) and [[page{i}]] text").unwrap();
        }
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new("doc.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(d.path().join("doc.md"));
        a.index_links();
        let t = std::time::Instant::now();
        update(&mut a, Action::InfoToggle);
        for _ in 0..10 {
            let _ = a.info_lines();
        }
        update(&mut a, Action::InfoToggle);
        update(&mut a, Action::ForwardToggle);
        let took = t.elapsed();
        assert_eq!(a.forward.as_ref().unwrap().rows.len(), 40_000);
        assert!(
            took < std::time::Duration::from_secs(10),
            "the card, ten frames of it and the pane took {took:?}"
        );
    }

    /// **An index note in a big folder opens without listing it per link.**
    ///
    /// Six thousand wikilinks that are not exact names — wrong case, or
    /// missing — in a folder of six thousand notes. A listing per link, and
    /// again per link for the card and for the pane, took over a minute
    /// here unoptimized; one listing per pass takes a twentieth of a second.
    #[test]
    fn an_index_note_in_a_big_folder_lists_it_once() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..6000 {
            std::fs::write(d.path().join(format!("note{i}.md")), "").unwrap();
        }
        let mut src = String::new();
        for i in 0..3000 {
            writeln!(src, "- [[Note{i}]] and [[gone{i}]]").unwrap();
        }
        let mut a = App::new("moc.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(d.path().join("moc.md"));
        let t = std::time::Instant::now();
        a.index_links();
        update(&mut a, Action::InfoToggle);
        update(&mut a, Action::InfoToggle);
        update(&mut a, Action::ForwardToggle);
        let took = t.elapsed();
        assert_eq!(a.wiki.len(), 3000, "every wrong-case name was found");
        assert!(
            took < std::time::Duration::from_secs(5),
            "resolving the links, the card and the pane took {took:?}"
        );
    }

    /// `hidden_blocks` as it was first written: every block asked about
    /// every fold, each fold's end found by its own scan. Slow, and plainly
    /// the rule — kept as the oracle the one-pass version must agree with.
    fn hidden_blocks_one_fold_at_a_time(a: &App) -> std::collections::HashSet<BlockIdx> {
        let mut spans: Vec<(u32, u32)> = a
            .folded
            .iter()
            .map(|&id| (a.doc.nodes[id.0 as usize].doc.end, a.doc.section_end(id)))
            .collect();
        spans.extend(a.folded_details.iter().filter_map(|&i| {
            a.doc
                .details
                .get(i as usize)
                .map(|r| (r.summary.end, r.end))
        }));
        (0..a.doc.block_count())
            .map(|i| BlockIdx(i as u32))
            .filter(|&b| {
                let start = a.doc.node_for_block(b).doc.start;
                spans.iter().any(|&(from, to)| start > from && start < to)
            })
            .collect()
    }

    /// Headings at random levels, paragraphs, and `<details>` regions that
    /// open and close around them — nested, back to back, or left open.
    fn foldable_source(shape: &[(u8, u8)]) -> String {
        let mut src = String::new();
        for (i, &(level, kind)) in shape.iter().enumerate() {
            let hashes = "#".repeat(usize::from(level));
            match kind {
                0 => writeln!(src, "{hashes} h{i}\n").unwrap(),
                1 => writeln!(src, "{hashes} h{i}\n\nbody {i}\n").unwrap(),
                2 => writeln!(src, "body {i}\n\nmore {i}\n").unwrap(),
                3 => writeln!(src, "<details><summary>s{i}</summary>\n\ninside {i}\n").unwrap(),
                4 => writeln!(src, "</details>\n").unwrap(),
                _ => writeln!(src, "> {hashes} q{i}\n>\n> quoted {i}\n").unwrap(),
            }
        }
        src
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(400))]

        /// Whatever is folded, the one-pass answer is the slow one's.
        #[test]
        fn the_hidden_blocks_are_the_same_found_in_one_pass_or_fold_by_fold(
            shape in proptest::collection::vec((1u8..=6, 0u8..6), 0..40),
            picks in proptest::collection::vec(proptest::prelude::any::<bool>(), 80),
        ) {
            let mut a = App::new("f.md".into(), Document::parse(&foldable_source(&shape)), 40, 12);
            let mut pick = picks.iter().copied().cycle();
            a.folded = a
                .doc
                .nodes
                .iter()
                .filter(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. }))
                .filter(|_| pick.next().unwrap())
                .map(|n| n.id)
                .collect();
            a.folded_details = (0..u32::try_from(a.doc.details.len()).unwrap())
                .filter(|_| pick.next().unwrap())
                .collect();
            proptest::prop_assert_eq!(a.hidden_blocks(), hidden_blocks_one_fold_at_a_time(&a));
        }
    }

    /// **Collapsing everything costs the document, not its square.**
    ///
    /// `git log | carrel` is a heading per commit. Finding what a fold hides
    /// asked every block about every fold, and every fold for its end by a
    /// scan of its own: 25,000 commits took three and a half seconds to
    /// collapse and three more on every resize after. The bound is a long
    /// way from both sides: about a second here unoptimized, and the old
    /// code needed about two minutes.
    #[test]
    fn collapsing_every_section_of_a_long_log_does_not_square_its_headings() {
        let mut src = String::new();
        // One level, as a log is: no section holds another, so nothing
        // short-circuits and every block is asked about every fold.
        for i in 0..100_000 {
            writeln!(src, "# commit {i}\n").unwrap();
        }
        let mut a = App::new("log.md".into(), Document::parse(&src), 60, 20);
        let t = std::time::Instant::now();
        update(&mut a, Action::FoldAll);
        a.on_resize(50, 20);
        let took = t.elapsed();
        assert_eq!(a.folded.len(), 100_000);
        assert!(
            took < std::time::Duration::from_secs(10),
            "collapse and a resize took {took:?}"
        );
    }

    const FOLD_SRC: &str = "\
# Alpha\n\nalpha one\n\nalpha two\n\n## Nested\n\nnested body\n\n# Beta\n\nbeta body with needle\n";

    fn heading_id(a: &App, name: &str) -> carrel_core::NodeId {
        a.doc
            .nodes
            .iter()
            .find(|n| {
                matches!(n.kind, carrel_core::NodeKind::Heading { .. })
                    && &a.doc.text[n.doc.start as usize..n.doc.end as usize] == name
            })
            .map(|n| n.id)
            .expect("heading")
    }

    #[test]
    fn folding_a_section_hides_its_rows_but_keeps_the_heading() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        let all = a.layout.total_rows();
        let alpha = heading_id(&a, "Alpha");
        a.folded.insert(alpha);
        a.relayout();
        assert!(a.layout.total_rows() < all, "the section's rows are gone");
        let hb = a.doc.block_at_doc(carrel_core::DocByte(
            a.doc.nodes[alpha.0 as usize].doc.start,
        ));
        assert!(a.layout.height(hb) > 0, "the folded heading stays visible");
        // Nested's heading is inside Alpha's span: hidden along with it.
        let nested = heading_id(&a, "Nested");
        let nb = a.doc.block_at_doc(carrel_core::DocByte(
            a.doc.nodes[nested.0 as usize].doc.start,
        ));
        assert_eq!(a.layout.height(nb), 0, "a nested heading folds away too");
    }

    #[test]
    fn folding_the_current_section_pulls_the_anchor_to_the_heading() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 6);
        let at = u32::try_from(a.doc.text.find("alpha two").unwrap()).unwrap();
        a.reveal_byte(at, 6, Where::Top);
        update(&mut a, Action::FoldToggle);
        let alpha = heading_id(&a, "Alpha");
        assert!(a.folded.contains(&alpha), "za folded the enclosing section");
        assert_eq!(
            a.view.anchor, a.doc.nodes[alpha.0 as usize].doc.start,
            "the anchor now sits on the heading"
        );
    }

    #[test]
    fn a_search_jump_unfolds_its_way_into_a_folded_section() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        update(&mut a, Action::FoldAll);
        assert!(!a.folded.is_empty());
        update(&mut a, Action::SearchOpen(Direction::Forward));
        for c in "needle".chars() {
            update(&mut a, Action::SearchKey(SearchKey::Char(c)));
        }
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        let m = a.matches.as_ref().expect("matches live");
        let byte = m.ranges[m.current.unwrap()].start;
        let b = a.doc.block_at_doc(carrel_core::DocByte(byte));
        assert!(
            a.layout.height(b) > 0,
            "the jump unfolded the match's section"
        );
        let beta = heading_id(&a, "Beta");
        assert!(!a.folded.contains(&beta), "Beta opened");
        let alpha = heading_id(&a, "Alpha");
        assert!(
            a.folded.contains(&alpha),
            "Alpha stays folded — not its path"
        );
    }

    #[test]
    fn unfold_all_restores_every_row_and_reload_keeps_named_folds() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        let all = a.layout.total_rows();
        update(&mut a, Action::FoldAll);
        assert!(a.layout.total_rows() < all);
        update(&mut a, Action::UnfoldAll);
        assert_eq!(a.layout.total_rows(), all);

        update(&mut a, Action::FoldAll);
        let keys = a.fold_keys();
        let folded_height = a.layout.total_rows();
        a.reload_from(FOLD_SRC);
        assert_eq!(a.fold_keys(), keys, "fold names outlive the old parse");
        assert_eq!(a.layout.total_rows(), folded_height);
    }

    #[test]
    fn a_completed_click_on_a_heading_toggles_its_fold() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        let alpha = heading_id(&a, "Alpha");
        let at = a.doc.nodes[alpha.0 as usize].doc.start;
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        assert!(a.folded.contains(&alpha), "click folds");
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        assert!(!a.folded.contains(&alpha), "click again unfolds");
    }

    #[test]
    fn a_drag_from_a_heading_still_selects_and_never_folds() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        let alpha = heading_id(&a, "Alpha");
        let at = a.doc.nodes[alpha.0 as usize].doc.start;
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectDrag((at + 3, at + 4)));
        update(&mut a, Action::SelectRelease);
        assert!(a.selection.is_none() || a.folded.is_empty());
        assert!(a.folded.is_empty(), "a drag is a selection, not a fold");
    }

    /// The frontend reports a double-click as press, release, then a second
    /// press as `SelectWord`. The first half is a completed click, so it
    /// folded the section — and selecting a heading word collapsed what was
    /// under it.
    #[test]
    fn a_double_click_on_a_heading_word_selects_it_and_leaves_the_fold_alone() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        let alpha = heading_id(&a, "Alpha");
        let at = a.doc.nodes[alpha.0 as usize].doc.start;
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        assert!(a.folded.contains(&alpha), "the first click folds, at once");
        update(&mut a, Action::Hover((3, 3)));
        update(&mut a, Action::SelectWord(at + 1));
        assert!(!a.folded.contains(&alpha), "the second press puts it back");
        update(&mut a, Action::SelectRelease);
        assert_eq!(a.clipboard.as_deref(), Some("Alpha"));

        // Folded to begin with, a double-click leaves it folded.
        update(&mut a, Action::FoldAt(at));
        assert!(a.folded.contains(&alpha));
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        update(&mut a, Action::SelectWord(at + 1));
        assert!(a.folded.contains(&alpha), "still folded");
    }

    /// Only the very next press undoes a click's fold: "Select word" from a
    /// menu opened afterwards is not the second half of a double-click.
    #[test]
    fn a_later_select_word_does_not_undo_a_clicks_fold() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        let alpha = heading_id(&a, "Alpha");
        let at = a.doc.nodes[alpha.0 as usize].doc.start;
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        update(&mut a, Action::ScrollTo(0));
        update(&mut a, Action::SelectWord(at + 1));
        assert!(a.folded.contains(&alpha), "the click stood");
    }

    #[test]
    fn a_click_on_plain_text_still_folds_nothing() {
        let mut a = App::new("f.md".into(), Document::parse(FOLD_SRC), 40, 10);
        let at = u32::try_from(a.doc.text.find("alpha one").unwrap()).unwrap();
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        assert!(a.folded.is_empty());
    }

    // --- <details> fold like a section ---

    const DETAILS_SRC: &str = concat!(
        "# Top\n\n",
        "<details>\n<summary>Click me</summary>\n\n",
        "hidden body prose\n\n",
        "</details>\n\n",
        "after the details\n"
    );

    #[test]
    fn folding_a_details_region_hides_its_body_and_keeps_its_summary() {
        // Tall enough to scroll the summary to the top. The fixture used to
        // get its height from the blank rows of the tag-only `</details>`
        // block, which no longer takes any.
        let src = format!("{DETAILS_SRC}\nmore\n\nmore\n\nmore\n");
        let mut a = App::new("d.md".into(), Document::parse(&src), 40, 10);
        assert_eq!(a.doc.details.len(), 1, "{:?}", a.doc.details);
        update(&mut a, Action::FoldToggle); // top block is the H1 → its section
        assert!(a.folded.contains(&a.doc.nodes[0].id), "za folded Top");
        update(&mut a, Action::UnfoldAll);

        // Scroll so the summary row is at the top; za must target the region.
        let sum = a.doc.details[0].summary.start;
        a.reveal_byte(sum, a.text_h(), crate::action::Where::Top);
        update(&mut a, Action::FoldToggle);
        assert!(a.folded_details.contains(&0), "za folded the region");
        // The summary text stays on the page; the body does not.
        let sum_block = a.doc.block_at_doc(carrel_core::DocByte(sum));
        assert!(a.layout.height(sum_block) > 0, "summary visible");
        let body_at = u32::try_from(a.doc.text.find("hidden body").unwrap()).unwrap();
        let body_block = a.doc.block_at_doc(carrel_core::DocByte(body_at));
        assert_eq!(a.layout.height(body_block), 0, "body folded away");
    }

    #[test]
    fn fold_all_folds_details_too_and_a_search_unfolds_them() {
        let mut a = App::new("d.md".into(), Document::parse(DETAILS_SRC), 40, 10);
        update(&mut a, Action::FoldAll);
        assert!(a.folded_details.contains(&0), "zM folds regions");
        update(&mut a, Action::SearchOpen(Direction::Forward));
        for c in "prose".chars() {
            update(&mut a, Action::SearchKey(SearchKey::Char(c)));
        }
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        let m = a.matches.as_ref().expect("matches live");
        let byte = m.ranges[m.current.unwrap()].start;
        let b = a.doc.block_at_doc(carrel_core::DocByte(byte));
        assert!(a.layout.height(b) > 0, "the jump unfolded its region");
        assert!(!a.folded_details.contains(&0));
    }

    #[test]
    fn a_click_on_a_summary_toggles_the_region() {
        let mut a = App::new("d.md".into(), Document::parse(DETAILS_SRC), 40, 10);
        let at = a.doc.details[0].summary.start + 2; // inside "Click me"
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        assert!(a.folded_details.contains(&0), "click folds");
        update(&mut a, Action::SelectAnchor((at, at + 1)));
        update(&mut a, Action::SelectRelease);
        assert!(!a.folded_details.contains(&0), "click again unfolds");
    }

    #[test]
    fn a_reload_keeps_details_folds_by_summary() {
        let mut a = App::new("d.md".into(), Document::parse(DETAILS_SRC), 40, 10);
        let all = a.layout.total_rows();
        update(&mut a, Action::FoldAll);
        assert!(a.layout.total_rows() < all, "details bodies went away");
        let folded_height = a.layout.total_rows();
        let keys = a.fold_keys();
        a.reload_from(DETAILS_SRC);
        let mut restored = a.fold_keys();
        restored.sort();
        let mut expected = keys;
        expected.sort();
        assert_eq!(restored, expected);
        assert_eq!(a.layout.total_rows(), folded_height);
    }

    // --- footnote % jumps ---

    /// Long enough to scroll: `Where::Top` must be able to land without
    /// clamping, which a five-row fixture never exercises.
    fn foot_src() -> String {
        // Definitions mid-document, with room after: `Where::Top` must land
        // without end-clamping, which a target in the last screenful never
        // allows.
        let mut s = String::new();
        for i in 0..60 {
            let _ = write!(s, "filler paragraph number {i}\n\n");
        }
        s.push_str("intro[^1] more[^2]\n\ntail\n\n[^1]: first note\n\n[^2]: second note\n\n");
        for i in 0..60 {
            let _ = write!(s, "afterward paragraph number {i}\n\n");
        }
        s
    }

    #[test]
    fn percent_jumps_from_a_reference_to_its_definition() {
        let src = foot_src();
        let mut a = App::new("f.md".into(), Document::parse(&src), 40, 40);
        a.file = Some(std::path::PathBuf::from("f.md"));
        // Stand on the first reference itself.
        let ref1 = a.doc.footnote_refs()[0].1;
        a.reveal_byte(ref1, a.text_h(), crate::action::Where::Middle);
        update(&mut a, Action::FootnoteJump);
        let def1 = a.doc.footnote_defs()[0].1;
        assert_eq!(a.view.anchor, def1, "landed at the definition");
        assert_eq!(a.history.len(), 1, "the jump pushed an undo entry");
        let top = a
            .doc
            .node_for_block(a.layout.block_at_row(a.view.scroll_row));
        assert_eq!(&*top.prefix.as_ref().expect("def label").text, "[^1]: ");
    }

    #[test]
    fn percent_round_trips_and_ctrl_o_returns() {
        let src = foot_src();
        let mut a = App::new("f.md".into(), Document::parse(&src), 40, 40);
        a.file = Some(std::path::PathBuf::from("f.md"));
        let def1 = a.doc.footnote_defs()[0].1;
        update(&mut a, Action::FootnoteJump); // top of doc wraps to pair one
        assert_eq!(a.view.anchor, def1);
        update(&mut a, Action::FootnoteJump); // inside the definition: back
        let ref1 = a.doc.footnote_refs()[0].1;
        assert!(
            a.view.anchor <= ref1,
            "returned above the reference, got {}",
            a.view.anchor
        );
        // Ctrl-O undoes each leg exactly.
        update(&mut a, Action::Back);
        assert_eq!(a.view.anchor, def1, "back at the definition");
        update(&mut a, Action::Back);
        assert_eq!(a.view.anchor, 0, "back at the very start");
    }

    /// Three references, a fourth that repeats the first, and their
    /// definitions under a heading of their own, with room after them.
    fn three_refs_src() -> String {
        let mut s = String::new();
        let filler = |s: &mut String, tag: &str, n: usize| {
            for i in 0..n {
                let _ = write!(s, "{tag} filler paragraph {i}\n\n");
            }
        };
        s.push_str("alpha[^a] opens.\n\n");
        filler(&mut s, "early", 20);
        s.push_str("beta[^b] in the middle.\n\n");
        filler(&mut s, "between", 3);
        s.push_str("gamma[^c] further on, and alpha again[^a].\n\n");
        filler(&mut s, "late", 40);
        s.push_str("# Notes\n\n[^a]: note a\n\n[^b]: note b\n\n[^c]: note c\n\n");
        filler(&mut s, "after", 60);
        s
    }

    /// Pick the context menu's "Go to the footnote text" for the reference
    /// at `byte`, through the real path: `MenuOpen`, then `MenuPick`.
    fn pick_footnote_row(a: &mut App, byte: u32) {
        update(
            a,
            Action::MenuOpen {
                at: (5, 5),
                byte: Some(byte),
            },
        );
        let i = a
            .menu
            .as_ref()
            .expect("a menu opened")
            .items
            .iter()
            .position(|it| it.label == "Go to the footnote text")
            .expect("the reference offers the row");
        update(a, Action::MenuPick(u32::try_from(i).unwrap()));
    }

    /// **The context menu goes to the footnote that was clicked**, not the
    /// one governing the top of the view. With `[^b]` the nearest reference
    /// above the view, a right-click on `[^c]` (visible further down) must
    /// land on `[^c]`'s definition — it landed on `[^b]`'s.
    #[test]
    fn the_context_menu_jumps_to_the_clicked_footnote() {
        let src = three_refs_src();
        let mut a = App::new("f.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(std::path::PathBuf::from("f.md"));
        let refs = a.doc.footnote_refs();
        let defs = a.doc.footnote_defs();
        let def = |name: &str| defs.iter().find(|(n, _)| &**n == name).unwrap().1;
        let (b, c) = (refs[1].1, refs[2].1);
        assert_eq!((&*refs[1].0, &*refs[2].0), ("b", "c"));
        // A filler paragraph between `[^b]` and `[^c]` is the top of the view.
        let between =
            u32::try_from(a.doc.text.find("between filler paragraph 1").unwrap()).unwrap();
        a.reveal_byte(between, a.text_h(), crate::action::Where::Top);
        let start = a.view.anchor;
        assert!(
            b < start && start < c,
            "[^b] above the view, [^c] below its top"
        );
        pick_footnote_row(&mut a, c + 1);
        assert_eq!(a.view.anchor, def("c"), "landed on [^c]'s definition");
        // Back returns to where the reader was, exactly.
        update(&mut a, Action::Back);
        assert_eq!(a.view.anchor, start, "Back returns to the view it left");
    }

    /// Two references to one footnote both lead to it; and a definition in a
    /// folded section is unfolded on the way, never left unreachable.
    #[test]
    fn the_context_menu_jump_shares_definitions_and_opens_folds() {
        let src = three_refs_src();
        let mut a = App::new("f.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(std::path::PathBuf::from("f.md"));
        let refs = a.doc.footnote_refs();
        let def_a = a.doc.footnote_defs()[0].1;
        let again = refs[3].1;
        assert_eq!(&*refs[3].0, "a", "the fourth reference repeats [^a]");
        // Fold the Notes section the definitions live in.
        let notes = u32::try_from(a.doc.text.find("Notes").unwrap()).unwrap();
        update(&mut a, Action::FoldAt(notes));
        assert!(!a.folded.is_empty(), "the Notes section folded");
        a.reveal_byte(again, a.text_h(), crate::action::Where::Middle);
        pick_footnote_row(&mut a, again);
        assert_eq!(a.view.anchor, def_a, "the repeat lands on [^a] too");
        assert!(a.folded.is_empty(), "the fold opened to show it");
    }

    /// A mark with no definition is not a button (2026-09-30), so the
    /// context menu does not offer to go to text that does not exist.
    #[test]
    fn a_footnote_with_no_text_offers_no_jump() {
        let mut a = App::new(
            "f.md".into(),
            Document::parse("a dangling[^x] mark\n\n"),
            60,
            20,
        );
        let x = u32::try_from(a.doc.text.find("[^x]").unwrap()).unwrap();
        update(
            &mut a,
            Action::MenuOpen {
                at: (5, 5),
                byte: Some(x + 1),
            },
        );
        let menu = a.menu.as_ref().expect("a menu opened");
        assert!(
            menu.items
                .iter()
                .all(|it| it.label != "Go to the footnote text"),
            "{:?}",
            menu.items.iter().map(|it| it.label).collect::<Vec<_>>()
        );
    }

    #[test]
    fn percent_on_a_document_without_footnotes_says_so() {
        let mut a = App::new("f.md".into(), Document::parse("plain prose only\n"), 40, 10);
        assert_eq!(update(&mut a, Action::FootnoteJump), Outcome::Redraw);
        assert!(
            a.note
                .as_deref()
                .is_some_and(|n| n.contains("no footnotes"))
        );
    }

    // --- forward links (l) ---

    #[test]
    fn the_forward_pane_lists_local_and_external_and_skips_fragments() {
        let src = concat!(
            "a [local](neighbour.md), a [wiki]([[Neighbour]]), ",
            "an [outside](https://example.com/x), and [here](#section).\n"
        );
        let mut a = App::new("f.md".into(), Document::parse(src), 40, 10);
        update(&mut a, Action::ForwardToggle);
        let f = a.forward.as_ref().expect("pane open");
        assert_eq!(f.rows.len(), 3, "fragments are not destinations");
        assert_eq!(
            f.rows[0].target.as_deref(),
            Some(std::path::Path::new("./neighbour.md"))
        );
        assert!(f.rows[1].dest.contains("Neighbour"), "{}", f.rows[1].dest);
        assert!(f.rows[2].target.is_none(), "external is never fetchable");
        assert_eq!(f.rows[0].label.as_deref(), Some("local"));
    }

    /// Was `opening_an_external_forward_link_says_so_and_fetches_nothing`.
    /// The wording changed and the destination now reaches your clipboard,
    /// but what the old name guarded is untouched: carrel fetches nothing,
    /// and it launches nothing either.
    #[test]
    fn opening_an_external_forward_link_copies_it_and_fetches_nothing() {
        let src = "see [that](https://example.com/elsewhere)\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 40, 10);
        update(&mut a, Action::ForwardToggle);
        assert_eq!(update(&mut a, Action::ForwardOpen), Outcome::Redraw);
        assert_eq!(
            a.clipboard.take().as_deref(),
            Some("https://example.com/elsewhere")
        );
        assert_eq!(a.note.as_deref(), Some("copied the link"));
        assert!(a.forward.is_some(), "the pane stays open");
    }

    #[test]
    fn following_an_external_link_copies_it_and_says_so() {
        let src = "see [that](https://example.com/x)\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 40, 10);
        update(&mut a, Action::LinkStep(1));
        assert_eq!(update(&mut a, Action::LinkFollow), Outcome::Redraw);
        assert_eq!(a.clipboard.take().as_deref(), Some("https://example.com/x"));
        assert_eq!(a.note.as_deref(), Some("copied the link"));
        assert!(a.doc.text.contains("that"), "and the reader has not moved");
    }

    /// Every scheme copies, because copying decides nothing: there is no
    /// program on the other end to protect. What must NOT happen is a
    /// scheme-bearing destination falling through to the local-path branch
    /// and being resolved as a filename.
    #[test]
    fn a_destination_with_any_scheme_is_copied_not_treated_as_a_path() {
        for dest in [
            "https://example.com/a",
            "mailto:someone@example.com",
            "ssh://host/repo.git",
            "javascript:alert(1)",
        ] {
            let src = format!("see [that]({dest})\n");
            let mut a = App::new("f.md".into(), Document::parse(&src), 40, 10);
            update(&mut a, Action::LinkStep(1));
            update(&mut a, Action::LinkFollow);
            assert_eq!(a.clipboard.take().as_deref(), Some(dest), "{dest}");
            assert_eq!(a.note.as_deref(), Some("copied the link"), "{dest}");
        }
    }

    /// The clipboard is pasted into a shell as often as into a browser, so the
    /// copier is exercised directly — a raw escape byte cannot be smuggled
    /// through a markdown link destination, but a document is not the only
    /// thing that reaches this function.
    #[test]
    fn a_url_carrying_control_characters_is_stripped_before_it_is_copied() {
        let mut a = App::new("f.md".into(), Document::parse("x\n"), 40, 10);
        copy_link(&mut a, "https://example.com/\u{1b}[31m\u{7}");
        let copied = a.clipboard.take().expect("copied");
        assert!(
            !copied.chars().any(char::is_control),
            "no control character may reach the clipboard: {copied:?}"
        );
        assert_eq!(copied, "https://example.com/[31m");
        assert_eq!(a.note.as_deref(), Some("copied the link"));
    }

    #[test]
    fn an_absurd_url_is_refused_rather_than_copied() {
        let mut a = App::new("f.md".into(), Document::parse("x\n"), 40, 10);
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL));
        copy_link(&mut a, &long);
        assert!(a.clipboard.is_none());
        assert_eq!(a.note.as_deref(), Some("that link is too long to copy"));
    }

    #[test]
    fn clicking_a_link_opens_it_without_selecting_it_first() {
        let src = "one [a](https://example.com/a) two [b](https://example.com/b)\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 60, 10);
        assert!(a.selected_link.is_none(), "nothing selected yet");
        assert_eq!(update(&mut a, Action::LinkOpen(1)), Outcome::Redraw);
        assert_eq!(a.clipboard.take().as_deref(), Some("https://example.com/b"));
    }

    /// A target from a frame that no longer describes the document — the
    /// reload race — must be inert rather than panicking on an index.
    #[test]
    fn link_open_past_the_end_is_inert() {
        let src = "one [a](https://example.com/a)\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 40, 10);
        assert_eq!(update(&mut a, Action::LinkOpen(99)), Outcome::Idle);
        assert!(a.clipboard.is_none());
    }

    /// The marker and the words beside it must fold the same thing, or the
    /// glyph is lying about what it does.
    #[test]
    fn the_fold_marker_folds_exactly_what_the_heading_row_folds() {
        let src = "# One\n\nbody\n\n# Two\n\nmore\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 40, 20);
        let head = a.doc.node_for_block(carrel_core::BlockIdx(0)).doc.start;

        assert_eq!(update(&mut a, Action::FoldAt(head)), Outcome::Redraw);
        let folded_by_marker: Vec<_> = a.folded.iter().copied().collect();
        assert_eq!(folded_by_marker.len(), 1, "one section folded");

        // The same byte through the click-on-the-row path.
        update(&mut a, Action::FoldAt(head));
        assert!(a.folded.is_empty(), "and the same byte unfolds it again");
    }

    #[test]
    fn a_fold_marker_click_on_nothing_foldable_is_inert() {
        let src = "just a paragraph\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 40, 10);
        assert_eq!(update(&mut a, Action::FoldAt(2)), Outcome::Idle);
    }

    /// A click in a pane already said which row it meant, so it selects and
    /// opens in one gesture — and it must open the row the pointer was on,
    /// not the row the keyboard cursor happened to be resting on.
    #[test]
    fn clicking_an_outline_row_jumps_to_that_row_not_the_selected_one() {
        // Tall sections, and a short window: on a document that fits the
        // screen the view cannot move, and "did it jump?" has no answer.
        let filler = "para\n\n".repeat(20);
        let src = format!("# Alpha\n\n{filler}# Beta\n\n{filler}# Gamma\n\n{filler}");
        let mut a = App::new("f.md".into(), Document::parse(&src), 60, 8);
        update(&mut a, Action::OutlineToggle);
        assert_eq!(a.outline.as_ref().unwrap().selected, 0, "cursor on Alpha");

        assert_eq!(update(&mut a, Action::OutlineJumpAt(2)), Outcome::Redraw);
        assert!(a.outline.is_none(), "the picker closes on a jump");
        let landed = a.doc.block_at_doc(carrel_core::DocByte(a.view.anchor));
        let text = a.doc.block_text(landed);
        assert!(text.contains("Gamma"), "landed on {text:?}, not Gamma");
    }

    #[test]
    fn clicking_a_bookmark_row_jumps_to_that_bookmark() {
        // Tall enough that `GoToEnd` actually moves: on a document that fits
        // the window the second toggle would land on the first mark and
        // REMOVE it, leaving nothing to click.
        let body = "para\n\n".repeat(40);
        let src = format!("# One\n\n{body}# Two\n\nlast\n");
        let mut a = App::new("f.md".into(), Document::parse(&src), 60, 8);
        update(&mut a, Action::MarkToggle); // mark the top
        update(&mut a, Action::GoToEnd);
        update(&mut a, Action::MarkToggle); // and the end
        update(&mut a, Action::MarkListToggle);
        assert_eq!(a.marks.len(), 2);

        assert_eq!(update(&mut a, Action::MarkListJumpAt(1)), Outcome::Redraw);
        assert_eq!(a.view.anchor, a.marks[1], "landed on the row clicked");
        assert!(a.mark_list.is_none(), "the list closes behind it");
    }

    /// A target left over from a frame that no longer describes the pane —
    /// the row vanished, the list refiltered — must be inert, never a panic
    /// and never the wrong row.
    #[test]
    fn a_pane_row_click_past_the_end_is_inert() {
        let src = "# One\n\nbody\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 60, 20);
        update(&mut a, Action::OutlineToggle);
        assert_eq!(update(&mut a, Action::OutlineJumpAt(99)), Outcome::Idle);
        assert!(a.outline.is_some(), "and the picker stays open");

        assert_eq!(update(&mut a, Action::MarkListJumpAt(0)), Outcome::Idle);
        assert_eq!(update(&mut a, Action::BacklinksOpenAt(0)), Outcome::Idle);
        assert_eq!(update(&mut a, Action::ForwardOpenAt(0)), Outcome::Idle);
    }

    #[test]
    fn clicking_a_forward_link_row_opens_that_row() {
        let src = "see [a](https://example.com/a) and [b](https://example.com/b)\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 60, 20);
        update(&mut a, Action::ForwardToggle);
        assert_eq!(a.forward.as_ref().unwrap().rows.len(), 2);

        assert_eq!(update(&mut a, Action::ForwardOpenAt(1)), Outcome::Redraw);
        assert_eq!(a.clipboard.take().as_deref(), Some("https://example.com/b"));
    }

    /// A click a pane swallowed changes nothing at all.
    #[test]
    fn an_absorbed_click_does_nothing() {
        let src = "# One\n\nbody\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 60, 20);
        let before = a.view.anchor;
        assert_eq!(update(&mut a, Action::Absorb), Outcome::Idle);
        assert_eq!(a.view.anchor, before);
        assert!(a.selection.is_none(), "and starts no selection");
    }

    #[test]
    fn duplicate_destinations_collapse_to_one_row() {
        let src = "one [x](dup.md), two [y](dup.md)\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 40, 10);
        update(&mut a, Action::ForwardToggle);
        assert_eq!(a.forward.as_ref().unwrap().rows.len(), 1);
    }

    // --- document info card (I) ---

    #[test]
    fn the_info_card_toggles_and_counts_the_document() {
        let src = "# Title\n\npara one[^a]\n\n```rust\nlet x;\n```\n\n| t |\n|---|\n| c |\n\n[^a]: note\n";
        let mut a = App::new("stats.md".into(), Document::parse(src), 40, 10);
        assert!(!a.info);
        update(&mut a, Action::InfoToggle);
        assert!(a.info);
        let rows = a.info_rows();
        let get = |k: &str| {
            rows.iter()
                .find(|(l, _)| *l == k)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        assert_eq!(get("document"), "stats.md");
        assert_eq!(get("headings"), "1");
        assert_eq!(get("code blocks"), "1");
        assert_eq!(get("tables"), "1");
        assert_eq!(get("footnotes"), "1 refs · 1 notes");
        assert_eq!(get("bookmarks"), "0");
        update(&mut a, Action::InfoToggle);
        assert!(!a.info);
    }

    /// A `[^x]` in a code span is not a footnote, for every reader of
    /// `footnote_refs`: the info card counts none, `%` says there are none,
    /// and the context menu over the span offers no footnote row.
    #[test]
    fn a_footnote_mark_in_backticks_is_code_to_every_consumer() {
        let src = "write `[^x]` for a footnote\n";
        let mut a = App::new("f.md".into(), Document::parse(src), 60, 12);
        let rows = a.info_rows();
        let get = |k: &str| {
            rows.iter()
                .find(|(l, _)| *l == k)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        assert_eq!(get("footnotes"), "0 refs · 0 notes");
        let at = u32::try_from(a.doc.text.find("[^x]").unwrap()).unwrap();
        let labels: Vec<_> = crate::menu::context(&a, at + 1)
            .iter()
            .map(|i| i.label)
            .collect();
        assert!(!labels.contains(&"Go to the footnote text"), "{labels:?}");
        update(&mut a, Action::FootnoteJump);
        assert_eq!(a.note.as_deref(), Some("no footnotes in this document"));
    }

    #[test]
    fn a_piped_document_reports_itself_as_stdin_with_no_mtime() {
        let a = App::new(String::new(), Document::parse("hello world\n"), 40, 10);
        assert_eq!(
            a.info_rows()
                .iter()
                .find(|(l, _)| *l == "document")
                .map(|(_, v)| v.clone()),
            Some("(stdin)".into())
        );
        assert!(a.mtime.is_none());
    }

    #[test]
    fn epoch_formats_as_a_civil_date() {
        assert_eq!(format_epoch(0), "1970-01-01 00:00 UTC");
        assert_eq!(
            format_epoch(59),
            "1970-01-01 00:00 UTC",
            "seconds never shown"
        );
        assert_eq!(
            format_epoch(86_400 * 19_000 + 3_600),
            "2022-01-08 01:00 UTC"
        );
    }

    // --- task jumping (X) ---

    #[test]
    fn x_jumps_through_tasks_and_wraps() {
        let mut src = String::new();
        for i in 0..30 {
            let _ = writeln!(src, "filler {i}");
            src.push_str("\n\n");
        }
        src.push_str("- [ ] one\n\n- [ ] two\n\n- [x] three done\n\n");
        for i in 0..30 {
            let _ = writeln!(src, "tail {i}");
            src.push_str("\n\n");
        }
        let mut a = App::new("t.md".into(), Document::parse(&src), 40, 40);
        // Four presses over three tasks: every one lands on A task, says
        // which and how many, and by press four the cycle has wrapped.
        let mut seen = Vec::new();
        for _ in 0..4 {
            update(&mut a, Action::TaskStep(1));
            let note = a.note.clone().expect("a note per jump");
            let idx: usize = note
                .split_whitespace()
                .nth(1)
                .and_then(|w| w.parse().ok())
                .expect("task N of M");
            seen.push(idx);
            let top = a.layout.block_at_row(a.view.scroll_row);
            assert!(
                a.doc
                    .node_for_block(top)
                    .prefix
                    .as_ref()
                    .is_some_and(|p| p.task.is_some()),
                "landed on a task: {note}"
            );
        }
        // The ORDER, not just the distinctness — a set of three passed while
        // `X` was walking 2, 1, 3, 2 and skipping the first task entirely.
        assert_eq!(seen, vec![1, 2, 3, 1], "X must walk tasks in order");

        // And backwards, from the top: the last task, then back through them.
        let mut a = App::new("t.md".into(), Document::parse(&src), 40, 40);
        let mut back = Vec::new();
        for _ in 0..4 {
            update(&mut a, Action::TaskStep(-1));
            let note = a.note.clone().expect("a note per jump");
            back.push(
                note.split_whitespace()
                    .nth(1)
                    .and_then(|w| w.parse::<usize>().ok())
                    .expect("task N of M"),
            );
        }
        assert_eq!(back, vec![3, 2, 1, 3], "N-style stepping walks back");
    }

    #[test]
    fn x_on_a_document_without_tasks_says_so() {
        let mut a = App::new("t.md".into(), Document::parse("nothing here\n"), 40, 10);
        assert_eq!(update(&mut a, Action::TaskStep(1)), Outcome::Redraw);
        assert!(
            a.note
                .as_deref()
                .is_some_and(|n| n.contains("no task lists")),
            "{:?}",
            a.note
        );
    }

    // --- auto-read (A) ---

    #[test]
    fn auto_read_ticks_drift_a_row_and_any_motion_stops_them() {
        let mut src = String::new();
        for i in 0..40 {
            let _ = writeln!(src, "filler {i}");
            src.push('\n');
        }
        let mut a = App::new("a.md".into(), Document::parse(&src), 40, 40);
        update(&mut a, Action::AutoToggle);
        assert!(a.auto_read);

        let before = a.view.scroll_row;
        assert_eq!(update(&mut a, Action::AutoTick), Outcome::Redraw);
        assert_eq!(a.view.scroll_row, before + 1, "one row per heartbeat");

        // The reader takes the wheel: any deliberate scroll detaches.
        update(&mut a, Action::Scroll(crate::action::Span::Line, -2));
        assert!(!a.auto_read);
        let frozen = a.view.scroll_row;
        assert_eq!(update(&mut a, Action::AutoTick), Outcome::Idle, "inert now");
        assert_eq!(a.view.scroll_row, frozen);
    }

    #[test]
    fn auto_read_stops_itself_at_the_end_of_the_document() {
        let mut a = App::new("a.md".into(), Document::parse("top\n\nbottom\n"), 40, 10);
        update(&mut a, Action::GoToEnd);
        update(&mut a, Action::AutoToggle);
        assert!(a.auto_read);
        // Already pinned to the end: the first tick has nowhere to go.
        update(&mut a, Action::AutoTick);
        assert!(!a.auto_read, "the end stops it");
        assert!(
            a.note.as_deref().is_some_and(|n| n.contains("the end")),
            "{:?}",
            a.note
        );
    }

    // --- the bookmark list (") ---

    #[test]
    fn the_outline_picker_ranks_fuzzy_matches_best_first() {
        // Both headings carry r-s-t in order; the tight one ranks first.
        let src = "# Results\n\nx\n\n# Rust\n\ny\n";
        let mut a = App::new("o.md".into(), Document::parse(src), 40, 10);
        update(&mut a, Action::OutlineToggle);
        for c in "rst".chars() {
            update(&mut a, Action::OutlineKey(SearchKey::Char(c)));
        }
        let matches = a.outline_matches();
        assert_eq!(matches.len(), 2);
        let first = a.doc.node_for_block(matches[0]);
        assert_eq!(
            &a.doc.text[first.doc.start as usize..first.doc.end as usize],
            "Rust",
            "the tighter run outranks the gappy one"
        );
    }

    #[test]
    fn the_mark_list_opens_preselected_and_jumps() {
        let src = "# One\n\nfirst body\n\n# Two\n\nsecond body\n";
        let mut a = App::new("m.md".into(), Document::parse(src), 40, 10);
        a.file = Some(std::path::PathBuf::from("m.md"));
        // Seed two marks at real block starts; a fixture this small cannot
        // scroll, so driving them through the view would double-mark one.
        let b0 = a.doc.node_for_block(BlockIdx(0)).doc.start;
        let b2 = a.doc.node_for_block(BlockIdx(2)).doc.start;
        // With no marks, the list declines to open and says why.
        update(&mut a, Action::MarkListToggle);
        assert!(
            a.note
                .as_deref()
                .is_some_and(|n| n.contains("no bookmarks"))
        );
        a.marks = vec![b0, b2];

        update(&mut a, Action::MarkListToggle);
        let sel = a.mark_list.expect("list open");
        // The view tops out on a fixture this small, so it sits above both
        // marks — the first one is "at or after" it.
        assert_eq!(a.marks[sel], b0, "pre-selected at or after the view");

        update(&mut a, Action::MarkListMove(-1));
        update(&mut a, Action::MarkListJump);
        assert!(a.mark_list.is_none(), "jump closes the list");
        assert_eq!(a.history.len(), 1, "Ctrl-O can undo the jump");
        let top = a.layout.block_at_row(a.view.scroll_row);
        assert_eq!(
            a.doc.node_for_block(top).doc.start,
            a.marks[0],
            "landed on the marked block"
        );
    }

    #[test]
    fn the_mark_list_cursor_saturates_and_clamps() {
        let mut a = App::new("m.md".into(), Document::parse("one\ntwo\n"), 40, 10);
        a.marks = vec![0, 8];
        update(&mut a, Action::MarkListToggle);
        update(&mut a, Action::MarkListMove(-9));
        assert_eq!(a.mark_list, Some(0), "saturates at the first");
        update(&mut a, Action::MarkListMove(9));
        assert_eq!(a.mark_list, Some(1), "clamps at the last");
        update(&mut a, Action::MarkListToggle);
        assert!(a.mark_list.is_none());
    }

    #[test]
    fn clearing_marks_under_the_open_list_keeps_the_cursor_honest() {
        let mut a = App::new("m.md".into(), Document::parse("one\ntwo\nthree\n"), 40, 10);
        a.marks = vec![0, 4, 10];
        update(&mut a, Action::MarkListToggle);
        update(&mut a, Action::MarkListMove(2));
        assert_eq!(a.mark_list, Some(2));
        // A mark cleared under the pane shrinks the rows; the cursor
        // re-clamps against the live list rather than pointing past it.
        a.marks.remove(2);
        update(&mut a, Action::MarkListMove(1));
        assert_eq!(a.mark_list, Some(1), "re-clamped to the new last");
    }

    #[test]
    fn za_outside_any_section_notes_instead_of_folding() {
        let mut a = App::new(
            "f.md".into(),
            Document::parse("plain text, no headings anywhere\n"),
            40,
            6,
        );
        update(&mut a, Action::FoldToggle);
        assert!(a.folded.is_empty());
        assert!(a.note.is_some(), "the note says why nothing happened");
    }

    #[test]
    fn toggling_the_breadcrumb_relayouts_and_persists_only_when_injected() {
        let cfg = tempfile::tempdir().unwrap();
        let mut a = App::new("x.md".into(), Document::parse("# H\n\nbody\n"), 40, 12);
        a.config_dir = Some(cfg.path().into());
        let tall = a.text_h();
        update(&mut a, Action::BreadcrumbToggle);
        assert!(!a.breadcrumb);
        assert_eq!(a.text_h(), tall + 1, "the band's row comes back to text");
        assert_eq!(
            crate::config::load_breadcrumb_in(cfg.path()),
            Some(false),
            "the choice persists into the injected dir"
        );
        update(&mut a, Action::BreadcrumbToggle);
        assert_eq!(a.text_h(), tall);
        assert_eq!(crate::config::load_breadcrumb_in(cfg.path()), Some(true));
    }

    #[test]
    fn the_band_costs_one_text_row_and_moves_the_top_edge() {
        let with_headings = Document::parse("# H\n\nbody\n");
        let a = App::new("x.md".into(), with_headings, 40, 12);
        assert!(a.band(), "breadcrumb defaults on and headings exist");
        assert_eq!(a.text_y(), 2, "crumb row + rule row");

        let plain = Document::parse("no headings here\n");
        let b = App::new("x.md".into(), plain, 40, 12);
        assert!(!b.band(), "no headings, no band");
        assert_eq!(b.text_y(), PAD_TOP);
        assert_eq!(
            a.text_h() + 1,
            b.text_h(),
            "the band replaces the pad row and adds one more"
        );
    }

    #[test]
    fn clicks_map_through_the_top_edge_in_both_band_states() {
        // Same document, band toggled: the first text row must hit the same
        // byte both ways. A one-row offset here is invisible to frame tests.
        let mut a = App::new("x.md".into(), Document::parse("# H\n\nabcdef\n"), 40, 12);
        let x = a.text_x_now();
        let with_band = a.doc_span_at(x, a.text_y());
        assert!(with_band.is_some(), "first text row hits content");
        a.breadcrumb = false;
        let without = a.doc_span_at(x, a.text_y());
        assert_eq!(
            with_band, without,
            "the same first visible cluster, either chrome"
        );
        assert_eq!(
            a.doc_span_at(x, 0),
            None,
            "the crumb row itself is not text"
        );
    }

    #[test]
    fn reload_from_appends_without_touching_the_anchor() {
        let mut a = App::new("(stdin)".into(), Document::parse(SRC), 20, 6);
        update(&mut a, Action::Scroll(Span::Line, 3));
        let anchor = a.view.anchor;
        let rows = a.layout.total_rows();
        a.reload_from(&format!("{SRC}\nappended tail paragraph here\n"));
        assert_eq!(a.view.anchor, anchor, "an append moves nothing");
        assert!(a.layout.total_rows() > rows, "the document grew");
        assert_eq!(a.note, None, "a streamed chunk is not a 'reloaded' event");
    }

    // --- bookmarks (2026-08-21) ---

    fn marked_app() -> App {
        let body: String = (0..40).fold(String::new(), |mut b, i| {
            use std::fmt::Write as _;
            let _ = write!(b, "Para {i} here.\n\n");
            b
        });
        App::new("t.md".into(), Document::parse(&body), 40, 8)
    }

    #[test]
    fn a_bookmark_toggles_and_lands_on_a_block_not_a_scroll_offset() {
        let mut a = marked_app();
        update(&mut a, Action::Scroll(Span::Line, 6));
        update(&mut a, Action::MarkToggle);
        assert_eq!(a.marks.len(), 1);
        let at = a.marks[0];
        // It sits on a block start, so `zz` and a resize cannot drift it off
        // the thing it marks.
        assert!(
            a.doc.nodes.iter().any(|n| n.doc.start == at),
            "the mark is not on a block boundary"
        );

        update(&mut a, Action::MarkToggle);
        assert!(a.marks.is_empty(), "the same key clears it");
    }

    #[test]
    fn the_quote_key_walks_the_bookmarks_and_wraps() {
        let mut a = marked_app();
        update(&mut a, Action::Scroll(Span::Line, 4));
        update(&mut a, Action::MarkToggle);
        update(&mut a, Action::Scroll(Span::Line, 20));
        update(&mut a, Action::MarkToggle);
        assert_eq!(a.marks.len(), 2);
        let (first, second) = (a.marks[0], a.marks[1]);

        update(&mut a, Action::GoToStart);
        update(&mut a, Action::MarkNext);
        let here = |a: &App| {
            a.doc
                .node_for_block(a.layout.block_at_row(a.view.scroll_row))
                .doc
                .start
        };
        assert_eq!(here(&a), first);
        update(&mut a, Action::MarkNext);
        assert_eq!(here(&a), second);
        update(&mut a, Action::MarkNext);
        assert_eq!(here(&a), first, "it wraps rather than stopping");
    }

    #[test]
    fn a_bookmark_survives_a_resize_because_it_is_a_doc_byte() {
        let mut a = marked_app();
        update(&mut a, Action::Scroll(Span::Line, 8));
        update(&mut a, Action::MarkToggle);
        let at = a.marks[0];
        a.on_resize(24, 8);
        assert_eq!(a.marks, vec![at], "reflow cannot move a doc byte");
        update(&mut a, Action::GoToStart);
        update(&mut a, Action::MarkNext);
        assert_eq!(
            a.doc
                .node_for_block(a.layout.block_at_row(a.view.scroll_row))
                .doc
                .start,
            at,
            "and it still lands on the same block at the new width"
        );
    }

    #[test]
    fn the_quote_key_says_so_when_there_is_nothing_to_go_to() {
        let mut a = marked_app();
        update(&mut a, Action::MarkNext);
        assert!(a.note.is_some());
    }

    // --- the diff adapter's policy (2026-08-21) ---

    const RAW_DIFF: &str = "\
diff --git a/x.rs b/x.rs
--- a/x.rs
+++ b/x.rs
@@ -1,2 +1,2 @@
-old
+new
";

    #[test]
    fn a_pipe_is_adapted_and_a_markdown_file_is_never_sniffed() {
        // The safety argument in one test: the SAME bytes are a diff on a
        // pipe and prose in a `.md` file.
        let piped = adapt(RAW_DIFF, true);
        assert!(
            piped
                .nodes
                .iter()
                .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. })),
            "a pipe should have become sections: {:?}",
            piped.text
        );

        // Not adapted: no sections, and the diff stays one run of prose.
        // (`--` becomes an en-dash here — smart punctuation, which is what
        // markdown parsing of a diff looks like and exactly why `.md` files
        // are never sniffed.)
        let as_markdown = adapt(RAW_DIFF, false);
        assert!(
            !as_markdown
                .nodes
                .iter()
                .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. })),
            "a .md file must not be restructured: {:?}",
            as_markdown.text
        );
        assert!(
            !as_markdown
                .nodes
                .iter()
                .any(|n| matches!(n.kind, carrel_core::NodeKind::CodeBlock { .. })),
            "nor fenced: {:?}",
            as_markdown.text
        );
    }

    #[test]
    fn a_markdown_document_about_diffs_survives_the_reader() {
        // The false-positive that the never-sniff-a-.md rule exists to stop.
        let doc = adapt(
            "# On diffs\n\nRun `git show`. Output starts `diff --git a/x b/x`.\n",
            false,
        );
        assert!(doc.text.contains("diff --git a/x b/x"), "{:?}", doc.text);
    }

    #[test]
    fn a_streamed_diff_is_adapted_on_every_append() {
        let mut a = App::new("(stdin)".into(), Document::parse(""), 60, 20);
        a.file = None;
        a.diff_ok = true;
        // Half a diff arrives…
        a.reload_from("diff --git a/x.rs b/x.rs\n@@ -1 +1 @@\n-old\n");
        let first = a.doc.block_count();
        // …then the rest.
        a.reload_from(RAW_DIFF);
        assert!(a.doc.block_count() >= first, "it re-parsed");
        assert!(
            a.doc
                .nodes
                .iter()
                .any(|n| matches!(n.kind, carrel_core::NodeKind::Heading { .. })),
            "still adapted after the append: {:?}",
            a.doc.text
        );
    }

    // --- follow mode and the block cursor (2026-08-21) ---

    fn streaming_app() -> App {
        let mut a = App::new(
            "(stdin)".into(),
            Document::parse(&"a line\n\n".repeat(60)),
            40,
            10,
        );
        a.file = None;
        a.streaming = true;
        a.piped = Some("a line\n\n".repeat(60));
        a
    }

    #[test]
    fn following_pins_the_view_to_the_end_as_the_document_grows() {
        let mut a = streaming_app();
        update(&mut a, Action::FollowToggle);
        assert!(a.following);
        let end = a.layout.max_scroll(a.text_h());
        assert_eq!(a.view.scroll_row, end, "F goes to the end at once");

        // Reparse itself follows the end, for files as well as pipes.
        a.reload_from(&"a line\n\n".repeat(120));
        let h = a.text_h();
        assert_eq!(a.view.scroll_row, a.layout.max_scroll(h));
        assert!(a.view.scroll_row > end, "the document really grew");
    }

    #[test]
    fn a_deliberate_move_detaches_but_an_incidental_one_does_not() {
        let mut a = streaming_app();
        update(&mut a, Action::FollowToggle);
        assert!(a.following);
        update(&mut a, Action::Scroll(Span::Line, -1));
        assert!(!a.following, "scrolling up detaches");

        update(&mut a, Action::FollowToggle);
        update(&mut a, Action::ThemeCycle);
        assert!(a.following, "cycling a theme is not a move");
        update(&mut a, Action::HintsToggle);
        assert!(a.following, "nor is folding the hints");

        // Scrolling DOWN is not a detach either — it is going the same way.
        update(&mut a, Action::Scroll(Span::Line, 1));
        assert!(a.following);
    }

    #[test]
    fn g_follows_only_while_the_document_is_still_growing() {
        let mut a = streaming_app();
        update(&mut a, Action::GoToEnd);
        assert!(a.following, "G on a growing document means keep me here");

        let mut b = streaming_app();
        b.streaming = false;
        update(&mut b, Action::GoToEnd);
        assert!(!b.following, "G on a finished document is just a jump");
    }

    #[test]
    fn the_code_cursor_steps_code_blocks_only_and_yank_copies_one() {
        let src = "intro\n\n```sh\nfirst cmd\n```\n\nprose between\n\n```sh\nsecond cmd\n```\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 40, 20);
        update(&mut a, Action::CodeStep(1));
        let one = a.code_focus.expect("a first code block");
        assert!(matches!(
            a.doc.node_for_block(one).kind,
            carrel_core::NodeKind::CodeBlock { .. }
        ));

        update(&mut a, Action::CodeStep(1));
        let two = a.code_focus.expect("a second code block");
        assert_ne!(one, two, "it stepped past the prose, not into it");
        assert!(matches!(
            a.doc.node_for_block(two).kind,
            carrel_core::NodeKind::CodeBlock { .. }
        ));

        update(&mut a, Action::YankBlock);
        assert_eq!(
            a.clipboard.take().as_deref(),
            Some("second cmd\n"),
            "the block's text, no fence"
        );
        assert_eq!(a.note.as_deref(), Some("copied 1 line"));

        // Past the last one, the cursor says so rather than moving.
        update(&mut a, Action::CodeStep(1));
        assert_eq!(a.code_focus, Some(two));
        assert!(a.note.is_some());
    }

    #[test]
    fn a_document_change_forgets_the_block_cursor_and_the_selection() {
        // Both of these index the OLD parse. `code_focus` surviving an open
        // was a reachable panic: step to a late code block, follow a link to
        // a shorter document, press `y`, and `node_for_block` indexed a block
        // that no longer existed. The selection surviving was quieter — the
        // copy took bytes from the new document at the old offsets.
        let src =
            "intro\n\n```sh\none\n```\n\nmid\n\n```sh\ntwo\n```\n\nmore\n\n```sh\nthree\n```\n";
        let d = tempfile::tempdir().unwrap();
        let small = d.path().join("small.md");
        std::fs::write(&small, "# Small\n").unwrap();

        for step in 1..=3 {
            let mut a = App::new("t.md".into(), Document::parse(src), 40, 20);
            for _ in 0..step {
                update(&mut a, Action::CodeStep(1));
            }
            let focused = a.code_focus.expect("a code block is focused");
            a.selection = Some(0..5);
            a.sel_anchor = Some((0, 5));

            a.open_path(&small).expect("the small document opens");

            assert_eq!(a.code_focus, None, "the block cursor indexed the old parse");
            assert_eq!(a.selection, None, "the selection indexed the old text");
            assert_eq!(a.sel_anchor, None);

            // The reported crash, exactly: `y` with a stale cursor.
            update(&mut a, Action::YankBlock);
            assert!(
                focused.get() < 12,
                "sanity: the old index was a real block in the old document"
            );
        }
    }

    #[test]
    fn only_regular_files_are_opened_as_documents() {
        // A FIFO, /dev/zero and most of /proc report length zero, so the size
        // guard passed and the unbounded read behind it ran anyway: reading a
        // FIFO blocked forever with the terminal in raw mode and the event
        // loop stalled, and /dev/zero read until the OOM killer arrived.
        // `[x](./pipe.md)` in any markdown file was enough to reach it.
        #[cfg(unix)]
        {
            let e = check_document_size(Path::new("/dev/null"))
                .expect_err("a character device is not a document");
            assert!(e.to_string().contains("not a regular file"), "{e}");
            assert!(read_document(Path::new("/dev/zero")).is_err());
        }
        let d = tempfile::tempdir().unwrap();
        assert!(
            check_document_size(d.path()).is_err(),
            "a directory is not a document either"
        );

        // And a real file still opens.
        let f = d.path().join("real.md");
        std::fs::write(&f, "# Real\n").unwrap();
        assert_eq!(read_document(&f).unwrap(), "# Real\n");
    }

    /// A Windows-1252 file with one stray byte could not be opened at all:
    /// "this is not text", though a pipe of the same bytes read fine. It
    /// opens now, with the byte as U+FFFD and a note saying why.
    #[test]
    fn a_stray_byte_opens_with_a_note_and_a_folder_is_called_one() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("old.md");
        std::fs::write(&f, b"# caf\xe9\n").unwrap();
        let mut a = app();
        a.open_path(&f).expect("a stray byte is not a binary");
        assert!(a.doc.text.contains("caf\u{FFFD}"), "{:?}", a.doc.text);
        assert!(
            a.note.as_deref().is_some_and(|n| n.contains("not UTF-8")),
            "{:?}",
            a.note
        );
        let e = check_document_size(d.path()).unwrap_err();
        assert!(open_failure_reason(&e).contains("folder"), "{e}");
    }

    #[test]
    fn a_link_out_of_the_library_asks_before_it_opens() {
        // `Path::join` with an absolute component discards the base, so this
        // needed no `..` at all to read any file on the system.
        let inside = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.md");
        std::fs::write(&secret, "# Secret\n\nnot yours\n").unwrap();
        let neighbour = inside.path().join("neighbour.md");
        std::fs::write(&neighbour, "# Neighbour\n\nfine\n").unwrap();

        let src = format!(
            "# Doc\n\n[out]({})\n\n[in](neighbour.md)\n",
            secret.display()
        );
        let mut a = App::new("doc.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(inside.path().join("doc.md"));
        a.library_root = Some(inside.path().to_path_buf());

        // First Enter on the escaping link: a note, and nothing opened.
        update(&mut a, Action::LinkStep(1));
        update(&mut a, Action::LinkFollow);
        assert!(
            a.note
                .as_deref()
                .unwrap_or_default()
                .contains("outside this folder"),
            "expected a confirmation note, got {:?}",
            a.note
        );
        assert!(
            !a.doc.text.contains("not yours"),
            "the document must NOT have opened on the first Enter"
        );

        // Second Enter on the same link opens it: containment is a speed
        // bump for a deliberate reader, not a wall.
        update(&mut a, Action::LinkFollow);
        assert!(
            a.doc.text.contains("not yours"),
            "a confirmed open must go through"
        );

        // A link that stays inside never asks.
        let mut a = App::new("doc.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(inside.path().join("doc.md"));
        a.library_root = Some(inside.path().to_path_buf());
        update(&mut a, Action::LinkStep(1)); // lands on link 0
        update(&mut a, Action::LinkStep(1)); // …then link 1, the in-library one
        update(&mut a, Action::LinkFollow);
        assert!(
            a.doc.text.contains("fine"),
            "an in-library link opens on the first Enter: {:?}",
            a.note
        );
    }

    #[test]
    fn stepping_to_another_link_abandons_a_pending_escape() {
        let inside = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.md");
        std::fs::write(&secret, "# Secret\n").unwrap();
        let src = format!("# D\n\n[a]({})\n\n[b](x.md)\n", secret.display());
        let mut a = App::new("doc.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(inside.path().join("doc.md"));
        a.library_root = Some(inside.path().to_path_buf());

        update(&mut a, Action::LinkStep(1));
        update(&mut a, Action::LinkFollow); // arms the confirmation
        update(&mut a, Action::LinkStep(1)); // …and moves off it
        update(&mut a, Action::LinkStep(-1)); // back again
        update(&mut a, Action::LinkFollow);
        assert!(
            a.note
                .as_deref()
                .unwrap_or_default()
                .contains("outside this folder"),
            "the confirmation must not survive a trip through another link"
        );
    }

    #[test]
    fn a_reload_forgets_the_block_cursor_too() {
        let src = "a\n\n```sh\none\n```\n\nb\n\n```sh\ntwo\n```\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 40, 20);
        update(&mut a, Action::CodeStep(1));
        update(&mut a, Action::CodeStep(1));
        assert!(a.code_focus.is_some());

        a.reload_from("# tiny\n");
        assert_eq!(a.code_focus, None);
        update(&mut a, Action::YankBlock); // must not panic
    }

    #[test]
    fn yank_with_no_cursor_takes_the_block_in_front_of_you() {
        let src = "intro\n\n```sh\nthe one\n```\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 40, 20);
        assert!(a.code_focus.is_none());
        update(&mut a, Action::YankBlock);
        assert_eq!(a.clipboard.take().as_deref(), Some("the one\n"));
    }

    #[test]
    fn a_document_with_no_code_says_so_instead_of_copying_prose() {
        let mut a = App::new("t.md".into(), Document::parse("just prose\n"), 40, 10);
        update(&mut a, Action::YankBlock);
        assert!(a.clipboard.is_none(), "prose is not a code block");
        assert!(a.note.is_some());
    }

    /// A folded section must not make a code block unreachable — the standing
    /// rule for every byte-targeted jump.
    #[test]
    fn stepping_to_a_code_block_inside_a_fold_unfolds_it() {
        let src = "# Head\n\n```sh\nhidden cmd\n```\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 40, 20);
        update(&mut a, Action::FoldAll);
        assert!(!a.folded.is_empty());
        update(&mut a, Action::CodeStep(1));
        let b = a.code_focus.expect("found it through the fold");
        assert!(
            a.layout.height(b) > 0,
            "the block is still hidden after stepping to it"
        );
    }

    #[test]
    fn reload_from_keeps_matches_live_across_an_append() {
        let mut a = App::new("(stdin)".into(), Document::parse("needle one\n"), 40, 8);
        update(&mut a, Action::SearchOpen(Direction::Forward));
        for c in "needle".chars() {
            update(&mut a, Action::SearchKey(SearchKey::Char(c)));
        }
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        assert_eq!(a.matches.as_ref().unwrap().len(), 1);
        a.reload_from("needle one\n\nand a second needle\n");
        assert_eq!(
            a.matches.as_ref().unwrap().len(),
            2,
            "the appended hit is found"
        );
    }

    #[test]
    fn a_pathless_document_resolves_links_from_the_working_directory() {
        let mut a = App::new("(stdin)".into(), Document::parse("x"), 20, 6);
        assert_eq!(a.doc_dir(), Path::new("."), "no file means the cwd");
        a.file = Some(PathBuf::from("/tmp/notes/n.md"));
        assert_eq!(a.doc_dir(), Path::new("/tmp/notes"));
    }

    #[test]
    fn following_a_link_out_of_a_piped_document_and_back_again() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("t.md");
        std::fs::write(&t, "# Target doc\n").unwrap();
        let src = format!("intro\n\n[go]({})\n", t.display());
        let mut a = App::new("(stdin)".into(), Document::parse(&src), 40, 8);
        a.piped = Some(src.clone());

        update(&mut a, Action::LinkStep(1)); // select the only link
        assert!(a.selected_link.is_some());
        update(&mut a, Action::LinkFollow);
        assert!(a.doc.text.contains("Target doc"), "the link opened");
        assert_eq!(a.file.as_deref(), Some(t.as_path()));

        update(&mut a, Action::Back);
        assert!(a.doc.text.contains("intro"), "the piped text came back");
        assert_eq!(a.file, None, "and it is pathless again");
        assert_eq!(a.path, "(stdin)");
    }

    #[test]
    fn reload_after_a_truncation_clamps_instead_of_panicking() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("live.md");
        std::fs::write(&f, SRC).unwrap();
        let mut a = App::new("live.md".into(), Document::parse(SRC), 20, 7);
        a.file = Some(f.clone());
        update(&mut a, Action::GoToEnd);

        std::fs::write(&f, "tiny\n").unwrap();
        a.reload().unwrap();
        assert!((a.view.anchor as usize) < a.doc.text.len().max(1));
        assert_eq!(a.view.scroll_row, 0, "a tiny doc has one screenful");
    }

    #[test]
    fn reload_reruns_the_search_and_clamps_the_current_index() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("live.md");
        std::fs::write(&f, "needle one\n\nneedle two\n").unwrap();
        let mut a = App::new(
            "live.md".into(),
            Document::parse("needle one\n\nneedle two\n"),
            40,
            8,
        );
        a.file = Some(f.clone());
        update(&mut a, Action::SearchOpen(Direction::Forward));
        for c in "needle".chars() {
            update(&mut a, Action::SearchKey(SearchKey::Char(c)));
        }
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        update(&mut a, Action::MatchStep(1)); // current = 1 of 2
        assert_eq!(a.matches.as_ref().unwrap().current, Some(1));

        std::fs::write(&f, "needle alone\n").unwrap();
        a.reload().unwrap();
        let m = a.matches.as_ref().unwrap();
        assert_eq!(m.len(), 1, "the count follows the new text");
        assert_eq!(m.current, Some(0), "current clamped into range");
    }

    #[test]
    fn reload_keeps_a_drag_clears_a_highlight_and_a_vanished_file_keeps_the_doc() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("live.md");
        std::fs::write(&f, SRC).unwrap();
        let mut a = App::new("live.md".into(), Document::parse(SRC), 20, 6);
        a.file = Some(f.clone());
        update(&mut a, Action::SelectAnchor((0, 1)));
        update(&mut a, Action::SelectDrag((4, 5)));
        assert!(a.selection.is_some());

        // A drag in progress outlives an append: the bytes it covers still
        // mean the same text (tests/drag_reload.rs covers the edits).
        std::fs::write(&f, format!("{SRC}\nmore\n")).unwrap();
        a.reload().unwrap();
        assert_eq!(a.selection, Some(0..5), "the drag goes on");
        // A finished selection is a highlight of the old parse, and clears.
        update(&mut a, Action::SelectRelease);
        std::fs::write(&f, format!("{SRC}\nmore\nand more\n")).unwrap();
        a.reload().unwrap();
        assert_eq!(a.selection, None, "old highlight, old parse");

        std::fs::remove_file(&f).unwrap();
        assert!(a.reload().is_err(), "vanished file reports the error");
        assert!(!a.doc.text.is_empty(), "the last good copy stays");
    }

    #[test]
    fn slash_enters_content_search_and_esc_backs_out_in_two_stages() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        update(&mut a, Action::HomeSearchMode);
        assert_eq!(a.home().unwrap().mode, HomeMode::Search);
        update(&mut a, Action::HomeKey(SearchKey::Char('x')));
        assert_eq!(a.home().unwrap().query, "x");
        update(&mut a, Action::HomeKey(SearchKey::Cancel));
        let h = a.home().unwrap();
        assert!(h.query.is_empty(), "first Esc clears the query");
        assert_eq!(h.mode, HomeMode::Search);
        update(&mut a, Action::HomeKey(SearchKey::Cancel));
        assert_eq!(a.home().unwrap().mode, HomeMode::Normal, "second leaves");
    }

    #[test]
    fn tab_reads_the_hits_as_a_document() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("doc.md");
        std::fs::write(&f, "# T\n\nthe needle sits here\n").unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 12);
        update(&mut a, Action::HomeSearchMode);
        for c in "needle".chars() {
            update(&mut a, Action::HomeKey(SearchKey::Char(c)));
        }
        // The loop normally streams these in; inject directly.
        if let Some(h) = a.home_mut() {
            h.hits.push(crate::grep::Hit {
                path: f.clone(),
                count: 1,
                first_line: "the needle sits here".into(),
                matches: vec![crate::grep::HitLine {
                    lineno: 3,
                    line: "the needle sits here".into(),
                }],
            });
        }
        update(&mut a, Action::HomeOpenResults);
        assert!(!a.is_home(), "the results read as a document");
        assert_eq!(a.file, None, "pathless, like a pipe");
        assert_eq!(a.path, "search: needle");
        assert_eq!(a.results_root.as_deref(), Some(d.path()));
        assert!(a.doc.text.contains("doc.md"), "a section per file");
        assert!(!a.doc.links.is_empty(), "with a link per match");
        assert!(a.matches.is_none(), "clean read, not a search");

        // …and `q` from it returns to the home screen it came from.
        update(&mut a, Action::CloseFile);
        assert!(a.is_home());
    }

    #[test]
    fn tab_with_no_results_says_so_and_stays() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        update(&mut a, Action::HomeSearchMode);
        update(&mut a, Action::HomeOpenResults);
        assert!(a.is_home(), "nowhere to read");
        assert!(a.home().unwrap().note.is_some(), "with a note saying so");
    }

    #[test]
    fn following_a_match_link_opens_its_file_at_its_line() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("doc.md");
        let mut body = String::new();
        for i in 1..=4 {
            let _ = writeln!(body, "filler line {i}");
        }
        body.push_str("the needle sits here\n");
        for i in 1..=40 {
            let _ = writeln!(body, "trailing filler {i}");
        }
        std::fs::write(&f, &body).unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 12);
        a.library_root = Some(d.path().to_path_buf());
        update(&mut a, Action::HomeSearchMode);
        if let Some(h) = a.home_mut() {
            h.query = "needle".into();
            h.hits.push(crate::grep::Hit {
                path: f.clone(),
                count: 1,
                first_line: "the needle sits here".into(),
                matches: vec![crate::grep::HitLine {
                    lineno: 5,
                    line: "the needle sits here".into(),
                }],
            });
        }
        update(&mut a, Action::HomeOpenResults);
        let id = a
            .doc
            .links
            .iter()
            .position(|l| l.contains("#L5"))
            .expect("a line link");
        update(
            &mut a,
            Action::LinkOpen(u32::try_from(id).unwrap_or(u32::MAX)),
        );
        assert_eq!(a.file.as_deref(), Some(f.as_path()));
        // Line 5 OF THE FILE. The five short lines are one paragraph and
        // wrap two or three to a row, so the needle is on the second visual
        // row — this used to assert row 4, the fifth ROW, which is where the
        // old row-counting jump went and is twenty words past the match.
        let mut rows = Vec::new();
        let block = a.layout.block_at_row(a.view.scroll_row);
        a.layout.rows_for(&a.doc, block, &mut rows);
        let top = &rows[(a.view.scroll_row - a.layout.row_start(block)) as usize];
        assert!(
            a.doc.text[top.doc.start as usize..top.doc.end as usize].contains("needle"),
            "the top row is the one holding source line 5: {:?}",
            &a.doc.text[top.doc.start as usize..top.doc.end as usize]
        );
        // The results are somewhere to come back to: open a hit, read it,
        // and `Back` is the results again — not the file list and a second
        // search.
        update(&mut a, Action::Back);
        assert_eq!(a.path, "search: needle");
        assert_eq!(a.file, None);
    }

    #[test]
    fn opening_a_search_hit_lands_on_the_first_match_with_n_ready() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("doc.md");
        std::fs::write(
            &f,
            "# T\n\nfiller\n\nthe needle sits here\n\nneedle again\n",
        )
        .unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 8);
        update(&mut a, Action::HomeSearchMode);
        for c in "needle".chars() {
            update(&mut a, Action::HomeKey(SearchKey::Char(c)));
        }
        // The loop normally streams these in; inject directly.
        if let Some(h) = a.home_mut() {
            h.hits.push(crate::grep::Hit {
                path: f.clone(),
                count: 2,
                first_line: "the needle sits here".into(),
                matches: Vec::new(),
            });
        }
        update(&mut a, Action::HomeOpen);
        assert!(!a.is_home(), "opened the hit");
        let m = a.matches.as_ref().expect("search is live");
        assert_eq!(m.len(), 2);
        assert_eq!(m.current, Some(0), "landed on the first match");
    }

    #[test]
    fn search_hits_selection_moves_and_clamps() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        update(&mut a, Action::HomeSearchMode);
        if let Some(h) = a.home_mut() {
            for i in 0..3 {
                h.hits.push(crate::grep::Hit {
                    path: PathBuf::from(format!("/x/{i}.md")),
                    count: 1,
                    first_line: String::new(),
                    matches: Vec::new(),
                });
            }
        }
        update(&mut a, Action::HomeMove(10));
        assert_eq!(a.home().unwrap().hit_selected, 2, "clamped to last hit");
        update(&mut a, Action::HomeMove(-10));
        assert_eq!(a.home().unwrap().hit_selected, 0);
    }

    #[test]
    fn editing_the_query_resets_the_hits() {
        let d = tempfile::tempdir().unwrap();
        let mut a = App::new_home(d.path().into(), vec![], 40, 10);
        update(&mut a, Action::HomeSearchMode);
        if let Some(h) = a.home_mut() {
            h.hits.push(crate::grep::Hit {
                path: PathBuf::from("/x/stale.md"),
                count: 1,
                first_line: String::new(),
                matches: Vec::new(),
            });
        }
        update(&mut a, Action::HomeKey(SearchKey::Char('q')));
        assert!(
            a.home().unwrap().hits.is_empty(),
            "stale hits cleared on edit"
        );
    }

    const MERMAID: &str = "intro paragraph\n\n```mermaid\ngraph TD\n a-->b\n```\n\ntail\n";

    #[test]
    fn diagram_art_arrival_is_just_another_reflow() {
        let mut a = App::new("t.md".into(), Document::parse(MERMAID), 40, 8);
        update(&mut a, Action::Scroll(Span::Line, 1));
        let anchor = a.view.anchor;
        let before = a.layout.total_rows();

        a.diagram_art.insert(BlockIdx(1), vec!["┌─┐".into(); 12]);
        a.relayout();

        assert_eq!(a.view.anchor, anchor, "the anchor is the authority");
        assert!(
            a.layout.total_rows() > before,
            "12 art rows grew a 2-line code block"
        );
    }

    #[test]
    fn m_toggles_rendered_blocks_between_art_and_source() {
        let mut a = App::new("t.md".into(), Document::parse(MERMAID), 40, 8);
        a.diagram_art.insert(BlockIdx(1), vec!["┌─┐".into(); 12]);
        a.relayout();
        let with_art = a.layout.total_rows();

        update(&mut a, Action::RenderedToggle);
        assert!(!a.show_rendered);
        assert_eq!(a.note.as_deref(), Some("diagrams: as text"));
        assert!(a.layout.total_rows() < with_art, "source rows are shorter");

        update(&mut a, Action::RenderedToggle);
        assert!(a.show_rendered);
        assert_eq!(a.note.as_deref(), Some("diagrams: drawn"));
        assert_eq!(a.layout.total_rows(), with_art);
    }

    /// `m` widened to cover math, so it must actually move math too -- the
    /// mermaid half passing is not evidence for the math half.
    #[test]
    fn m_also_flips_math_between_art_and_source() {
        let mut a = App::new(
            "t.md".into(),
            Document::parse("$$\\frac{a+b}{c}$$\n"),
            40,
            12,
        );
        let b = *a.math_art.keys().next().expect("math art");
        assert_eq!(a.math_form(b, 40), MathForm::Display);
        let with_art = a.layout.height(b);

        update(&mut a, Action::RenderedToggle);
        assert_eq!(a.math_form(b, 40), MathForm::Source, "m reaches math");
        assert!(
            a.layout.height(b) < with_art,
            "the source form is one wrapped line, shorter than three art rows"
        );

        update(&mut a, Action::RenderedToggle);
        assert_eq!(a.math_form(b, 40), MathForm::Display);
        assert_eq!(a.layout.height(b), with_art);
    }

    #[test]
    fn opening_another_file_clears_the_art() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("other.md");
        std::fs::write(&f, "plain\n").unwrap();
        let mut a = App::new("t.md".into(), Document::parse(MERMAID), 40, 8);
        a.diagram_art.insert(BlockIdx(1), vec!["┌─┐".into(); 3]);
        a.open_path(&f).unwrap();
        assert!(a.diagram_art.is_empty(), "old blocks, old art");
    }

    #[test]
    fn a_resize_leaves_the_match_set_and_current_index_untouched() {
        let mut a = app();
        update(&mut a, Action::SearchOpen(Direction::Forward));
        update(&mut a, Action::SearchKey(SearchKey::Char('a')));
        update(&mut a, Action::SearchKey(SearchKey::Accept));
        let ranges = a.matches.as_ref().unwrap().ranges.clone();
        let current = a.matches.as_ref().unwrap().current;

        a.on_resize(11, 6);

        assert_eq!(a.matches.as_ref().unwrap().ranges, ranges, "mdfried #52");
        assert_eq!(a.matches.as_ref().unwrap().current, current);
    }

    // --- one modal pane at a time ---

    /// Every pane, menu, prompt and popup that can be up, read straight off
    /// the fields — deliberately NOT through `App::pane`, so a field that
    /// function forgets still shows up here as a second thing on screen.
    pub(crate) fn open_panes(a: &App) -> Vec<&'static str> {
        let mut v = Vec::new();
        let mut add = |on: bool, name| {
            if on {
                v.push(name);
            }
        };
        add(a.lightbox.is_some(), "lightbox");
        add(a.notes.pane.is_some() || a.notes.draft.is_some(), "notes");
        add(a.menu.is_some(), "menu");
        add(a.help.is_some(), "help");
        add(a.settings.is_some(), "settings");
        add(a.outline.is_some(), "outline");
        add(a.mark_list.is_some(), "bookmarks");
        add(a.backlinks.is_some(), "backlinks");
        add(a.forward.is_some(), "forward");
        add(a.info, "info");
        add(a.peek.is_some(), "peek");
        add(a.searching(), "search");
        add(
            a.home()
                .is_some_and(|h| h.mode == crate::home::HomeMode::Picker),
            "picker",
        );
        v
    }

    const MODAL_DOC: &str = "# One\n\nSee [two](two.md) and a note[^n].\n\n\
        ![alt](pic.png)\n\n## Two\n\nMore text.\n\n[^n]: the note\n";

    /// A reader with something to show in every pane: headings, a link, an
    /// image, a footnote, a bookmark, and a file on disk to find links to.
    fn modal_reader() -> (App, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("one.md");
        std::fs::write(&file, MODAL_DOC).unwrap();
        let mut a = App::new(
            file.display().to_string(),
            Document::parse(MODAL_DOC),
            80,
            24,
        );
        a.file = Some(file);
        update(&mut a, Action::MarkToggle);
        a.note = None;
        (a, dir)
    }

    /// Every way to put something modal on the reader's screen, and the
    /// name `open_panes` gives what it opens.
    fn reader_openers(a: &App) -> Vec<(&'static str, Action)> {
        let mark = a.doc.footnote_refs()[0].1;
        vec![
            ("help", Action::HelpToggle),
            ("settings", Action::SettingsToggle),
            ("outline", Action::OutlineToggle),
            ("bookmarks", Action::MarkListToggle),
            ("backlinks", Action::BacklinksToggle),
            ("forward", Action::ForwardToggle),
            ("info", Action::InfoToggle),
            ("notes", Action::NotesToggle),
            ("notes", Action::NoteEdit),
            ("lightbox", Action::ImageOpen(None)),
            ("search", Action::SearchOpen(Direction::Forward)),
            (
                "menu",
                Action::MenuOpen {
                    at: (2, 2),
                    byte: None,
                },
            ),
            (
                "peek",
                Action::FootnotePeek {
                    at: (2, 2),
                    byte: mark,
                },
            ),
        ]
    }

    /// The reported bug was `I` then `h`: the info card painted over the
    /// help sheet that owned the keys. The rule it broke is general — at
    /// most one modal thing is up, whatever opens next and wherever it
    /// came from. A plain pane opener REPLACES the pane that is up (the
    /// `≡` rule); one that also acts on the page is refused; nothing is
    /// ever drawn over a note being written. Walked as a matrix so a new
    /// pane has to join it: every opener, tried against every open pane.
    #[test]
    fn at_most_one_pane_is_ever_open_whatever_opens_next() {
        let (probe, _dir) = modal_reader();
        let openers = reader_openers(&probe);
        let mut tried = 0;
        let mut stacked = Vec::new();
        for &(first, open_first) in &openers {
            let (mut a, _dir) = modal_reader();
            update(&mut a, open_first);
            assert_eq!(open_panes(&a), vec![first], "{open_first:?} opens {first}");
            for &(second, open_second) in &openers {
                if second == first {
                    continue;
                }
                let (mut a, _dir) = modal_reader();
                update(&mut a, open_first);
                update(&mut a, open_second);
                let now = open_panes(&a);
                // A footnote peek is a parenthesis, not a pane (see
                // `peek_and_tags`): whatever comes next closes it and then
                // happens. A plain opener replaces any other owner but a
                // draft; anything else is refused.
                let draft = open_first == Action::NoteEdit;
                let want = if first == "peek" || (Pane::switches(open_second) && !draft) {
                    second
                } else {
                    first
                };
                if now != vec![want] {
                    stacked.push(format!("{first} + {open_second:?} -> {now:?}"));
                }
                tried += 1;
            }
        }
        assert!(tried > 140, "the matrix must be walked, got {tried}");
        // The owner stays the only thing up: nothing opens over it, and
        // nothing is left open under something else.
        assert!(
            stacked.is_empty(),
            "{} pairs stacked:\n{}",
            stacked.len(),
            stacked.join("\n")
        );
    }

    /// `Enter` on an image block with no link picked opens the lightbox —
    /// so `LinkFollow` IS an opener, and `opened_by` must say so or the
    /// one-pane rule cannot refuse it. With the info card up (whose own map
    /// does not bind Enter, but a synthetic action can arrive), it put the
    /// lightbox over the card and left the card open under it.
    #[test]
    fn following_on_an_image_is_an_opener_the_open_pane_refuses() {
        assert_eq!(
            Pane::opened_by(Action::LinkFollow),
            Some(Opens::Pane(Pane::Lightbox))
        );
        let src = "![alt](pic.png)\n\n# One\n\nSee [two](two.md) and a note[^n].\n\n\
                   ## Two\n\n[^n]: the note\n";
        let fresh = || {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("one.md");
            std::fs::write(&file, src).unwrap();
            let mut a = App::new(file.display().to_string(), Document::parse(src), 80, 24);
            a.file = Some(file);
            update(&mut a, Action::MarkToggle);
            a.note = None;
            (a, dir)
        };
        // The control: with nothing up, the same action opens the lightbox.
        let (mut a, _dir) = fresh();
        update(&mut a, Action::LinkFollow);
        assert_eq!(open_panes(&a), vec!["lightbox"]);

        let (probe, _dir) = fresh();
        let mut stacked = Vec::new();
        for (name, open) in reader_openers(&probe) {
            if matches!(name, "lightbox" | "peek") {
                continue;
            }
            let (mut a, _dir) = fresh();
            update(&mut a, open);
            assert_eq!(open_panes(&a), vec![name], "{open:?}");
            update(&mut a, Action::LinkFollow);
            if open_panes(&a) != vec![name] {
                stacked.push(format!("{name} -> {:?}", open_panes(&a)));
            }
        }
        assert!(stacked.is_empty(), "{}", stacked.join("\n"));
    }

    /// Leaving a document — for the file list (`close_file`) or for another
    /// document (`open_path`) — closes every pane that belongs to it, and
    /// the two exits agree on which those are. Settings and the help sheet
    /// are the app's, not the document's: both have the same rows on the
    /// home screen, so they stay. The two exits kept separate lists, and
    /// neither was complete: `open_path` left the info card and the outline
    /// up over the next document, `close_file` the lightbox and a menu
    /// whose rows named bytes of the text that had just gone.
    #[test]
    fn both_ways_out_of_a_document_close_the_same_panes() {
        let (probe, _dir) = modal_reader();
        let mut wrong = Vec::new();
        for (name, open) in reader_openers(&probe) {
            // A note being written refuses the exit instead, so it stays
            // too — `a_note_being_written_is_never_left_behind`.
            let stays = matches!(name, "help" | "settings") || open == Action::NoteEdit;
            let want: Vec<&str> = if stays { vec![name] } else { vec![] };
            for exit in ["close_file", "open_path"] {
                let (mut a, dir) = modal_reader();
                let other = dir.path().join("two.md");
                std::fs::write(&other, "# Two\n\ntext\n").unwrap();
                a.home_stash = Some(Box::new(Home::new(dir.path().into(), Vec::new())));
                update(&mut a, open);
                assert_eq!(open_panes(&a), vec![name], "{open:?}");
                if open == Action::NoteEdit {
                    // Covered by its own test; here only the pane list.
                    let _ = close_file(&mut a);
                    let _ = a.open_path(&other);
                } else if exit == "close_file" {
                    close_file(&mut a);
                    assert!(a.is_home());
                } else {
                    a.open_path(&other).unwrap();
                }
                if open_panes(&a) != want {
                    wrong.push(format!("{name} after {exit}: {:?}", open_panes(&a)));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// **A note being written is never discarded by leaving its document.**
    /// `close_document_panes` — the one list both exits use — set the
    /// draft to `None`, contradicting the rule that only the draft's own
    /// keys (save, or Esc on purpose) end it. No action reaches an exit
    /// with a draft up today (the notes pane takes every action first), so
    /// the exits refuse it themselves rather than trusting every future
    /// caller: neither `close_file` nor `open_path` leaves, the draft and
    /// the document are as they were, and the reader is told why.
    #[test]
    fn a_note_being_written_is_never_left_behind() {
        for exit in ["close_file", "open_path"] {
            let (mut a, dir) = modal_reader();
            let other = dir.path().join("two.md");
            std::fs::write(&other, "# Two\n\ntext\n").unwrap();
            a.home_stash = Some(Box::new(Home::new(dir.path().into(), Vec::new())));
            update(&mut a, Action::NoteEdit);
            for c in "half a thought".chars() {
                update(&mut a, Action::NoteInput(crate::action::NoteKey::Char(c)));
            }
            let text = a.doc.text.clone();
            if exit == "close_file" {
                assert_eq!(close_file(&mut a), Outcome::Redraw);
                assert!(!a.is_home(), "{exit}: left the document");
            } else {
                assert!(a.open_path(&other).is_err(), "{exit}: opened another");
            }
            assert_eq!(a.doc.text, text, "{exit}: the document changed");
            assert_eq!(
                a.notes.draft.as_ref().map(|d| d.text.as_str()),
                Some("half a thought"),
                "{exit}: the draft was dropped"
            );
            assert!(
                a.note.as_deref().is_some_and(|n| n.contains("note")),
                "{exit}: nothing said why: {:?}",
                a.note
            );
        }
    }

    /// The home screen's half of the matrix: the help sheet, settings, the
    /// folder dialog and a menu, each tried against the others — each gives
    /// way to the next, and only one is ever up.
    #[test]
    fn on_the_home_screen_too_one_pane_gives_way_to_the_next() {
        let openers = [
            ("help", Action::HelpToggle),
            ("settings", Action::SettingsToggle),
            ("picker", Action::PickerOpen),
            (
                "menu",
                Action::MenuOpen {
                    at: (2, 2),
                    byte: None,
                },
            ),
        ];
        let dir = tempfile::tempdir().unwrap();
        let mut stacked = Vec::new();
        for (first, open_first) in openers {
            for (second, open_second) in openers {
                if first == second {
                    continue;
                }
                let mut a = App::new_home(dir.path().into(), Vec::new(), 80, 24);
                update(&mut a, open_first);
                assert_eq!(open_panes(&a), vec![first], "{open_first:?}");
                update(&mut a, open_second);
                if open_panes(&a) != vec![second] {
                    stacked.push(format!("{first} + {second} -> {:?}", open_panes(&a)));
                }
            }
        }
        assert!(stacked.is_empty(), "{}", stacked.join("\n"));
    }

    /// The status row's `⌂` and `q quit` are chrome, clickable beside a
    /// list pane, and both end in `close_file`. The pane must not follow
    /// the reader back to the file list: there it covered the list, took
    /// its keys, and described a document that was no longer open.
    #[test]
    fn going_home_leaves_the_documents_panes_behind() {
        for (name, open) in [
            ("info", Action::InfoToggle),
            ("forward", Action::ForwardToggle),
            ("backlinks", Action::BacklinksToggle),
            ("bookmarks", Action::MarkListToggle),
        ] {
            for leave in [Action::CloseFile, Action::GoHome] {
                let (mut a, dir) = modal_reader();
                a.home_stash = Some(Box::new(Home::new(dir.path().into(), Vec::new())));
                update(&mut a, open);
                assert_eq!(open_panes(&a), vec![name]);
                update(&mut a, leave);
                assert!(a.is_home(), "{leave:?} went home");
                assert_eq!(
                    open_panes(&a),
                    Vec::<&str>::new(),
                    "{name} followed {leave:?} home"
                );
            }
        }
    }

    /// The bookmark list's selection indexes the marks, and a reload can
    /// merge or drop them. Enter on the row the list showed selected did
    /// nothing, because the index pointed past the last mark.
    #[test]
    fn a_reload_that_drops_a_bookmark_keeps_the_list_selection_on_a_row() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("m.md");
        std::fs::write(&f, "one\n\ntwo\n\nthree\n").unwrap();
        let src = std::fs::read_to_string(&f).unwrap();
        let mut a = App::new("m.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(f.clone());
        let two = a.doc.node_for_block(BlockIdx(1)).doc.start;
        let three = a.doc.node_for_block(BlockIdx(2)).doc.start;
        a.marks = vec![two, three];
        update(&mut a, Action::MarkListToggle);
        update(&mut a, Action::MarkListMove(1));
        assert_eq!(a.mark_list, Some(1));
        std::fs::write(&f, "one\n\ntwo\n").unwrap();
        a.reload().unwrap();
        assert_eq!(a.marks.len(), 1, "{:?}", a.marks);
        assert_eq!(a.mark_list, Some(0), "re-clamped to the one row left");
        update(&mut a, Action::MarkListJump);
        assert!(a.mark_list.is_none(), "Enter jumped and closed the list");
        // And a reload that leaves no marks closes the list.
        update(&mut a, Action::MarkListToggle);
        assert!(a.mark_list.is_some());
        std::fs::write(&f, "").unwrap();
        a.reload().unwrap();
        assert!(a.marks.is_empty());
        assert!(a.mark_list.is_none());
    }

    /// A menu's rows carry the doc bytes of the parse it opened on; a
    /// reload under it made `Select word` on "alpha" select "first".
    #[test]
    fn a_reload_closes_an_open_menu() {
        let src = "first paragraph here\n\nsecond alpha word\n";
        let mut a = App::new("t.md".into(), Document::parse(src), 60, 20);
        let byte = u32::try_from(a.doc.text.find("alpha").unwrap()).unwrap();
        update(
            &mut a,
            Action::MenuOpen {
                at: (5, 5),
                byte: Some(byte),
            },
        );
        assert!(a.menu.is_some());
        a.reload_from(
            "# A brand new heading on top\n\nfirst paragraph here\n\nsecond alpha word\n",
        );
        assert!(a.menu.is_none(), "the menu's bytes belong to the old parse");
        update(&mut a, Action::MenuPick(0));
        assert!(
            a.selection.is_none(),
            "a pick after the reload does nothing"
        );
    }

    /// Rendered display math is art: rows that hold no byte. With one of
    /// them on top, a same-size resize put the reader on the gap below
    /// the art. Every art row now restores to the block's first.
    #[test]
    fn rows_of_art_on_top_restore_to_the_art_not_below_it() {
        let src = include_str!("../tests/corpus/conformance.md");
        for (cols, rows) in [(40u16, 14u16), (80, 24), (120, 30)] {
            let mut a = App::new("t.md".into(), Document::parse(src), cols, rows);
            let h = a.text_h();
            let mut seen = 0;
            for i in 0..a.doc.block_count() {
                let b = BlockIdx(i as u32);
                if !matches!(a.doc.node_for_block(b).kind, carrel_core::NodeKind::Math) {
                    continue;
                }
                let content = a.layout.content_height(&a.doc, b);
                if content < 2 {
                    continue; // shown inline or as source: not art
                }
                let first = a.layout.row_start(b);
                for row in first..first + content {
                    if row > a.layout.max_scroll(h) {
                        continue;
                    }
                    a.view.scroll_to(&a.doc, &a.layout, row, h);
                    a.on_resize(cols, rows);
                    assert_eq!(
                        a.view.scroll_row, first,
                        "{cols}x{rows}: art row {row} of the block at {first} came back elsewhere"
                    );
                    seen += 1;
                }
            }
            assert!(
                seen > 0,
                "{cols}x{rows}: the corpus has display math shown as art"
            );
        }
    }

    /// With the blank row above a heading on top, the reader is still in
    /// the section above, as the breadcrumb says; the outline used to
    /// preselect the heading below.
    #[test]
    fn the_outline_preselects_the_section_a_gap_row_is_in() {
        let tail = "more\n\n".repeat(40);
        let src = format!("# One\n\nfirst body\n\n# Two\n\nsecond body\n\n{tail}");
        let mut a = App::new("t.md".into(), Document::parse(&src), 60, 20);
        let body = BlockIdx(1);
        let gap = a.layout.row_start(body) + a.layout.content_height(&a.doc, body);
        let h = a.text_h();
        a.view.scroll_to(&a.doc, &a.layout, gap, h);
        assert_eq!(
            a.layout.block_at_row(a.view.scroll_row),
            body,
            "the gap under the body is on top"
        );
        update(&mut a, Action::OutlineToggle);
        assert_eq!(a.outline.as_ref().unwrap().selected, 0, "still in One");
    }

    /// A live reload carries bookmarks by the rule saved places use: an
    /// agent prepending a release to a CHANGELOG adds another `### Fixed`
    /// above, and the mark on the old one moved up to the new one.
    #[test]
    fn a_reload_that_adds_a_copy_above_leaves_a_bookmark_on_its_own_copy() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("c.md");
        std::fs::write(&f, "# Log\n\n## Old\n\n### Fixed\n\n- old thing\n").unwrap();
        let src = std::fs::read_to_string(&f).unwrap();
        let mut a = App::new("c.md".into(), Document::parse(&src), 60, 20);
        a.file = Some(f.clone());
        let fixed = u32::try_from(a.doc.text.find("Fixed").unwrap()).unwrap();
        a.marks = vec![
            a.doc
                .node_for_block(a.doc.block_at_doc(DocByte(fixed)))
                .doc
                .start,
        ];
        std::fs::write(
            &f,
            "# Log\n\n## New\n\n### Fixed\n\n- new thing\n\n## Old\n\n### Fixed\n\n- old thing\n",
        )
        .unwrap();
        a.reload().unwrap();
        let old = a.doc.text.rfind("Fixed").unwrap(); // the copy under Old
        assert_eq!(a.marks.len(), 1);
        assert_eq!(
            a.doc.block_at_doc(DocByte(a.marks[0])),
            a.doc.block_at_doc(DocByte(u32::try_from(old).unwrap())),
            "the mark stays under ## Old"
        );
    }

    /// `zM` from inside a subsection folds both levels; the reader belongs
    /// on the outer heading, the one still on the page.
    #[test]
    fn collapse_all_from_a_subsection_lands_on_the_heading_still_shown() {
        let mut src = String::new();
        for n in 0..40 {
            let _ = write!(src, "# S{n}\n\nintro\n\n## S{n} sub\n\n");
            for l in 0..6 {
                let _ = write!(src, "S{n} body {l}\n\n");
            }
        }
        let mut a = App::new("t.md".into(), Document::parse(&src), 60, 20);
        a.view
            .set_anchor(u32::try_from(a.doc.text.find("S20 body 3").unwrap()).unwrap());
        a.relayout();
        update(&mut a, Action::FoldAll);
        let b = a.doc.block_at_doc(DocByte(a.view.anchor));
        assert!(
            a.layout.height(b) > 0,
            "the anchor is on a row that is shown"
        );
        let top = a.layout.block_at_row(a.view.scroll_row);
        let s20 = u32::try_from(a.doc.text.find("S20").unwrap()).unwrap();
        assert_eq!(top, a.doc.block_at_doc(DocByte(s20)), "S20 is on top");
    }

    /// A frontend that builds its own actions can name a byte an empty
    /// document does not have; the menu opens as the global one.
    #[test]
    fn a_menu_at_a_byte_of_an_empty_document_opens_without_a_panic() {
        let mut a = App::new("t.md".into(), Document::parse(""), 80, 24);
        update(
            &mut a,
            Action::MenuOpen {
                at: (4, 5),
                byte: Some(0),
            },
        );
        assert!(a.menu.is_some());
    }

    /// `cmd > PLAN.md` empties the file, then writes it. The reload in
    /// between had no paragraph to keep the place by, and the next one
    /// chained from that: the reader came back at the top with no marks.
    #[test]
    fn an_empty_or_partial_write_in_between_loses_neither_the_place_nor_the_marks() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("plan.md");
        let mut full = String::new();
        for n in 0..200 {
            let _ = write!(
                full,
                "Paragraph {n} says something distinct about item {n}.\n\n"
            );
        }
        std::fs::write(&f, &full).unwrap();
        for between in [String::new(), full[..1200].to_string()] {
            let mut a = App::new("plan.md".into(), Document::parse(&full), 80, 24);
            a.file = Some(f.clone());
            let at = |a: &App, n: usize| {
                u32::try_from(a.doc.text.find(&format!("Paragraph {n} ")).unwrap()).unwrap()
            };
            a.view.set_anchor(at(&a, 100));
            a.relayout();
            a.marks = vec![at(&a, 50)];
            std::fs::write(&f, &between).unwrap();
            a.reload().unwrap();
            std::fs::write(&f, &full).unwrap();
            a.reload().unwrap();
            assert_eq!(
                a.view.anchor,
                at(&a, 100),
                "the place, through {} bytes",
                between.len()
            );
            assert_eq!(
                a.marks,
                vec![at(&a, 50)],
                "the mark, through {} bytes",
                between.len()
            );
        }
    }

    /// The hold is let go of the moment the reader moves: their new place
    /// is theirs, and a later reload must not drag them back.
    #[test]
    fn a_reader_who_moves_after_a_short_write_keeps_where_they_moved_to() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("plan.md");
        let mut full = String::new();
        for n in 0..200 {
            let _ = write!(full, "Paragraph {n} here.\n\n");
        }
        std::fs::write(&f, &full).unwrap();
        let mut a = App::new("plan.md".into(), Document::parse(&full), 80, 24);
        a.file = Some(f.clone());
        a.view
            .set_anchor(u32::try_from(a.doc.text.find("Paragraph 100 ").unwrap()).unwrap());
        a.relayout();
        std::fs::write(&f, &full[..300]).unwrap();
        a.reload().unwrap();
        update(&mut a, Action::GoToStart);
        let moved = a.view.anchor;
        std::fs::write(&f, &full).unwrap();
        a.reload().unwrap();
        assert_eq!(a.view.anchor, moved, "not dragged back to Paragraph 100");
    }

    /// The hold is tried first, never instead: a paragraph rewritten for
    /// good is followed by the place the new text gives.
    #[test]
    fn an_edit_to_the_paragraph_read_then_an_insert_above_keeps_to_that_paragraph() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("plan.md");
        let mut body = String::new();
        for n in 0..60 {
            let _ = write!(
                body,
                "Paragraph {n} says something distinct about item {n}.\n\n"
            );
        }
        let v1 = body.replace("Paragraph 30 says", "Paragraph 30 TARGET says");
        let v2 = v1.replace("TARGET says", "TARGET (revised) says");
        let mut pre = String::new();
        for n in 0..40 {
            let _ = write!(
                pre,
                "New preface paragraph {n} inserted above everything.\n\n"
            );
        }
        let v3 = format!("{pre}{v2}");
        std::fs::write(&f, &v1).unwrap();
        let mut a = App::new("plan.md".into(), Document::parse(&v1), 80, 24);
        a.file = Some(f.clone());
        a.view
            .set_anchor(u32::try_from(a.doc.text.find("Paragraph 30 ").unwrap()).unwrap());
        a.relayout();
        std::fs::write(&f, &v2).unwrap();
        a.reload().unwrap();
        let blk = |a: &App| a.doc.block_at_doc(DocByte(a.view.anchor));
        let t = u32::try_from(a.doc.text.find("Paragraph 30 ").unwrap()).unwrap();
        assert_eq!(
            blk(&a),
            a.doc.block_at_doc(DocByte(t)),
            "v2 still on its paragraph"
        );
        std::fs::write(&f, &v3).unwrap();
        a.reload().unwrap();
        let t = u32::try_from(a.doc.text.find("Paragraph 30 ").unwrap()).unwrap();
        let got = &a.doc.text[a.view.anchor as usize..]
            [..40.min(a.doc.text.len() - a.view.anchor as usize)];
        assert_eq!(
            blk(&a),
            a.doc.block_at_doc(DocByte(t)),
            "v3 dragged to {got:?}"
        );
    }

    #[test]
    fn an_edit_to_a_marked_paragraph_then_an_insert_above_keeps_the_mark_on_it() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("plan.md");
        let mut body = String::new();
        for n in 0..60 {
            let _ = write!(
                body,
                "Paragraph {n} says something distinct about item {n}.\n\n"
            );
        }
        let v1 = body.replace("Paragraph 30 says", "Paragraph 30 TARGET says");
        let v2 = v1.replace("TARGET says", "TARGET (revised) says");
        let mut pre = String::new();
        for n in 0..40 {
            let _ = write!(
                pre,
                "New preface paragraph {n} inserted above everything.\n\n"
            );
        }
        let v3 = format!("{pre}{v2}");
        std::fs::write(&f, &v1).unwrap();
        let mut a = App::new("plan.md".into(), Document::parse(&v1), 80, 24);
        a.file = Some(f.clone());
        a.view
            .set_anchor(u32::try_from(a.doc.text.find("Paragraph 50 ").unwrap()).unwrap());
        a.relayout();
        a.marks = vec![u32::try_from(a.doc.text.find("Paragraph 30 ").unwrap()).unwrap()];
        std::fs::write(&f, &v2).unwrap();
        a.reload().unwrap();
        std::fs::write(&f, &v3).unwrap();
        a.reload().unwrap();
        let t = u32::try_from(a.doc.text.find("Paragraph 30 ").unwrap()).unwrap();
        let got = &a.doc.text[a.marks[0] as usize..][..40];
        assert_eq!(
            a.doc.block_at_doc(DocByte(a.marks[0])),
            a.doc.block_at_doc(DocByte(t)),
            "mark dragged to {got:?}"
        );
    }

    /// The library is the file list's root, read live: Backspace moved the
    /// list to the parent, but a copy taken at startup still named the child,
    /// so an image beside a document in a sibling folder was refused.
    #[test]
    fn the_library_follows_the_file_list_when_it_moves() {
        let d = tempfile::tempdir().unwrap();
        let px = d.path().canonicalize().unwrap();
        std::fs::create_dir_all(px.join("A")).unwrap();
        std::fs::create_dir_all(px.join("B")).unwrap();
        std::fs::write(px.join("A/a.md"), "# a\n").unwrap();
        std::fs::write(px.join("B/b.md"), "![pic](pic.png)\n").unwrap();
        std::fs::write(px.join("B/pic.png"), b"png").unwrap();
        let mut a = App::new_home(px.join("A"), vec![], 80, 24);
        assert_eq!(a.library_root(), Some(px.join("A").as_path()));
        update(&mut a, Action::HomeUp);
        assert_eq!(a.library_root(), Some(px.as_path()));
        // Reading from the list keeps the list's root behind the document.
        a.open_path(&px.join("B/b.md")).unwrap();
        assert_eq!(a.library_root(), Some(px.as_path()));
        assert!(!a.escapes_library(&px.join("B/pic.png")));
        assert!(a.escapes_library(d.path().parent().unwrap()));
    }

    #[test]
    fn a_file_opened_directly_is_rooted_at_the_cwd_it_lies_inside() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().canonicalize().unwrap().join("repo");
        let other = d.path().canonicalize().unwrap().join("other");
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        std::fs::create_dir_all(repo.join("assets")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let guide = repo.join("docs/guide.md");
        std::fs::write(&guide, "![x](../assets/x.png)\n").unwrap();
        std::fs::write(repo.join("assets/x.png"), b"png").unwrap();
        let far = other.join("doc.md");
        std::fs::write(&far, "x\n").unwrap();

        // `carrel docs/guide.md` from the repository: ../assets is inside.
        let root = direct_open_root(&guide, Some(&repo));
        assert_eq!(root, repo);
        assert!(!escapes_root(&root, &repo.join("docs/../assets/x.png")));
        // `carrel ../other/doc.md` from the repository: its own folder only,
        // so the repository it was opened from is outside.
        let root = direct_open_root(&far, Some(&repo));
        assert_eq!(root, other);
        assert!(escapes_root(&root, &repo.join("assets/x.png")));
        // No working directory, or a file that does not resolve: own folder.
        assert_eq!(direct_open_root(&guide, None), repo.join("docs"));
        let ghost = repo.join("docs/ghost.md");
        assert_eq!(direct_open_root(&ghost, Some(&repo)), repo.join("docs"));
        assert_eq!(direct_open_root(Path::new("doc.md"), None), Path::new("."));
    }

    /// The hold keeps the reader's own place and the latest few, deduped.
    #[test]
    fn a_reload_hold_keeps_the_first_place_and_the_latest() {
        use crate::state::{Kept, Place};
        let p = |n: u32| Place::Src {
            src: n,
            delta: 0,
            block: Some(Kept {
                hash: u64::from(n),
                nth: 0,
                off: 0,
                prev: None,
                next: None,
            }),
        };
        let mut held = Vec::new();
        for n in 0..10 {
            held = hold_places(held, p(n));
        }
        assert_eq!(held, vec![p(0), p(7), p(8), p(9)]);
        assert_eq!(hold_places(held.clone(), p(9)), held, "no duplicate");
        assert_eq!(
            hold_places(Vec::new(), Place::Legacy(3)),
            vec![],
            "a place with no block holds nothing"
        );
    }
}
