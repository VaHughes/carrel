//! Key events to [`Action`]s, with vim's count register.
//!
//! Binding lives here and nowhere else — discipline #4: a GTK frontend
//! produces the same intents from entirely different input, so nothing
//! downstream of this file knows a keyboard exists. This is the one module
//! of the terminal frontend that maps key EVENTS; what the keys are called
//! and what the printed tables say they do is data, in [`crate::keymap`],
//! which the state layer reads without compiling against crossterm.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::action::{Action, Direction, Edge, SearchKey, Span, Where};
use crate::home::HomeMode;

/// Vim's pending input state: a count, and the one-key prefixes `g` and `z`.
#[derive(Debug, Default)]
pub struct Keys {
    count: Option<u32>,
    pending_g: bool,
    pending_z: bool,
}

impl Keys {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Take the pending count, defaulting to 1, and clear it.
    fn take(&mut self) -> i32 {
        i32::try_from(self.count.take().unwrap_or(1)).unwrap_or(i32::MAX)
    }

    fn clear(&mut self) {
        self.count = None;
        self.pending_g = false;
        self.pending_z = false;
    }

    /// Notes own text input while editing and list navigation otherwise.
    #[must_use]
    pub fn map_notes(key: KeyEvent, editing: bool) -> Option<Action> {
        use crate::action::NoteKey as N;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if editing {
            let key = erase_alias(key);
            if stray_chord(key, "csjwu") {
                return None;
            }
            let input = match key.code {
                KeyCode::Esc => N::Cancel,
                KeyCode::Char('c') if ctrl => N::Cancel,
                KeyCode::Char('s') if ctrl => N::Save,
                KeyCode::Char('j') if ctrl => N::Newline,
                KeyCode::Char('w') if ctrl => N::DeleteWord,
                KeyCode::Char('u') if ctrl => N::DeleteToLineStart,
                KeyCode::Enter => N::Save,
                KeyCode::Backspace => N::Backspace,
                KeyCode::Delete => N::Delete,
                KeyCode::Left => N::Left,
                KeyCode::Right => N::Right,
                KeyCode::Home => N::Home,
                KeyCode::End => N::End,
                KeyCode::Char(c) if !is_chord(key) => N::Char(c),
                _ => return None,
            };
            return Some(Action::NoteInput(input));
        }
        let key = esc_alias(key);
        if stray_chord(key, "c") {
            return None;
        }
        match key.code {
            // The one chord every dispatcher answers: raw mode clears ISIG,
            // so nothing else can honor it. The list did not, and Ctrl-C
            // over the notes did nothing at all.
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Esc | KeyCode::Char('q' | 'V') => Some(Action::NotesToggle),
            KeyCode::Down | KeyCode::Char('j') => Some(Action::NoteMove(1)),
            KeyCode::Up | KeyCode::Char('k') => Some(Action::NoteMove(-1)),
            KeyCode::Enter => Some(Action::NoteJump),
            KeyCode::Char('a' | 'e') => Some(Action::NoteEdit),
            KeyCode::Char('d') | KeyCode::Delete => Some(Action::NoteDelete),
            KeyCode::Char('E') => Some(Action::NotesExport),
            KeyCode::Char('C') => Some(Action::NotesCopy),
            KeyCode::Char('Q') => Some(Action::Quit),
            _ => None,
        }
    }

    /// Map one key press. `searching` selects the search-prompt binding set.
    #[allow(clippy::too_many_lines)] // Keep the reader bindings in one dispatcher.
    pub fn map(&mut self, key: KeyEvent, searching: bool) -> Option<Action> {
        if searching {
            return Self::map_search(key);
        }
        let key = esc_alias(key);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // Two-key prefixes resolve before anything else.
        if self.pending_g {
            self.pending_g = false;
            return match key.code {
                KeyCode::Char('g') if !is_chord(key) => Some(Action::GoToStart),
                _ => None,
            };
        }
        if self.pending_z {
            self.pending_z = false;
            if stray_chord(key, "") {
                return None;
            }
            return match key.code {
                KeyCode::Char('z') => Some(Action::Recenter(Where::Middle)),
                KeyCode::Char('t') => Some(Action::Recenter(Where::Top)),
                KeyCode::Char('b') => Some(Action::Recenter(Where::Bottom)),
                KeyCode::Char('a') => Some(Action::FoldToggle),
                KeyCode::Char('M') => Some(Action::FoldAll),
                KeyCode::Char('R') => Some(Action::UnfoldAll),
                _ => None,
            };
        }
        if stray_chord(key, READER_CHORDS) {
            return None;
        }

        match key.code {
            KeyCode::Left if key.modifiers.contains(KeyModifiers::SHIFT) => {
                Some(Action::TableScroll {
                    block: None,
                    delta: -self.take(),
                })
            }
            KeyCode::Right if key.modifiers.contains(KeyModifiers::SHIFT) => {
                Some(Action::TableScroll {
                    block: None,
                    delta: self.take(),
                })
            }
            // Ctrl chords first: Ctrl-B must not fall through to plain `b`.
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Char('Q') => Some(Action::Quit),
            KeyCode::Char('T') => Some(Action::ThemeCycle),
            KeyCode::Char('t') => Some(Action::TableToggle),
            KeyCode::Char('d') if ctrl => Some(Action::Scroll(Span::HalfPage, self.take())),
            KeyCode::Char('u') if ctrl => Some(Action::Scroll(Span::HalfPage, -self.take())),
            KeyCode::Char('f') if ctrl => Some(Action::Scroll(Span::Page, self.take())),
            KeyCode::Char('b') if ctrl => Some(Action::Scroll(Span::Page, -self.take())),
            KeyCode::Char('e') if ctrl => Some(Action::Scroll(Span::Line, self.take())),
            KeyCode::Char('y') if ctrl => Some(Action::Scroll(Span::Line, -self.take())),

            // `0` extends an open count and is otherwise ignored: with no
            // horizontal scroll it has no "start of line" job to compete with.
            KeyCode::Char(c @ '0'..='9') if c != '0' || self.count.is_some() => {
                let d = u32::from(c as u8 - b'0');
                self.count = Some(self.count.unwrap_or(0).saturating_mul(10).saturating_add(d));
                None
            }

            KeyCode::Char('q') => Some(Action::CloseFile),
            KeyCode::Char('h') | KeyCode::F(1) => Some(Action::HelpToggle),
            KeyCode::Char('H') => Some(Action::HintsToggle),
            KeyCode::Char('B') => Some(Action::BreadcrumbToggle),
            // `g` is the gg prefix, so the info card takes `I`, beside the
            // other capital toggles.
            KeyCode::Char('I') => Some(Action::InfoToggle),
            KeyCode::Char('S') => Some(Action::FocusToggle),
            // `m` is the mark key (vim), so rendered-blocks moved to `r`
            // — a better mnemonic for "render" than `m` ever was.
            KeyCode::Char('r') => Some(Action::RenderedToggle),
            KeyCode::Char('m') => Some(Action::MarkToggle),
            KeyCode::Char('\'') => Some(Action::MarkNext),
            // `'` walks the marks blind; `"` — its keyboard neighbour, and
            // vim's register-quote — shows the whole list.
            KeyCode::Char('"') => Some(Action::MarkListToggle),
            // Vim's "go to match", applied to footnotes: reference ↔
            // definition, with Ctrl-O as the way back.
            KeyCode::Char('%') => Some(Action::FootnoteJump),
            // The same key the file list uses, so the tags page is one key
            // away from wherever the reader is.
            KeyCode::Char('#') => Some(Action::HomeTags),
            // After a reload: where the document changed.
            KeyCode::Char('c') if !ctrl => Some(Action::ChangeStep(self.take())),
            KeyCode::Char('F') => Some(Action::FollowToggle),
            KeyCode::Char('A') => Some(Action::AutoToggle),
            KeyCode::Char('L') => Some(Action::BacklinksToggle),
            // The mirror: `L` asks who points here, `l` asks what this
            // points at.
            KeyCode::Char('l') => Some(Action::ForwardToggle),
            KeyCode::Char(']') => Some(Action::CodeStep(self.take())),
            KeyCode::Char('[') => Some(Action::CodeStep(-self.take())),
            // eXecute-point: the next unchecked-or-checked task in the file.
            KeyCode::Char('X') => Some(Action::TaskStep(self.take())),
            KeyCode::Char('y') => Some(Action::YankBlock),
            KeyCode::Char('v') => Some(Action::HighlightAdd),
            KeyCode::Char('a') => Some(Action::NoteEdit),
            KeyCode::Char('V') => Some(Action::NotesToggle),
            KeyCode::Char('M') => Some(Action::NoteNext),

            KeyCode::Char('j') | KeyCode::Down => Some(Action::Scroll(Span::Line, self.take())),
            KeyCode::Char('k') | KeyCode::Up => Some(Action::Scroll(Span::Line, -self.take())),
            KeyCode::Char(' ') | KeyCode::PageDown => Some(Action::Scroll(Span::Page, self.take())),
            KeyCode::Char('b') | KeyCode::PageUp => Some(Action::Scroll(Span::Page, -self.take())),

            // `g` and `z` open a two-key sequence — but ONLY unmodified.
            // The arms below have no `ctrl` guard of their own, so Ctrl-G
            // and Ctrl-Z used to arm the prefix too and then swallow
            // whatever was pressed next, with nothing on screen to say a
            // prefix was pending. Ctrl-Z in particular is the suspend
            // reflex, and carrel runs with signals off, so the reader got
            // an invisible dead state instead of the job control they
            // expected. Unmodified they are vim's own keys, untouched.
            KeyCode::Char('g') if !ctrl => {
                self.pending_g = true;
                None
            }
            KeyCode::Char('z') if !ctrl => {
                self.pending_z = true;
                None
            }
            // Widen / narrow the reading measure. All three spellings of
            // each sign, because a beginner reaching for zoom presses
            // whichever one their keyboard shows.
            KeyCode::Char('+' | '=') => Some(Action::MeasureStep(1)),
            KeyCode::Char('-' | '_') => Some(Action::MeasureStep(-1)),
            KeyCode::Home => Some(Action::GoToStart),
            // Vim counts rows from 1; the row index is 0-based, so `1G` and
            // `gg` agree and `0G` cannot underflow.
            KeyCode::Char('G') | KeyCode::End => match self.count.take() {
                Some(n) => Some(Action::GoToRow(n.saturating_sub(1))),
                None => Some(Action::GoToEnd),
            },

            KeyCode::Char('}') => Some(Action::BlockStep(self.take())),
            KeyCode::Char('{') => Some(Action::BlockStep(-self.take())),

            // `,` is the preferences key in a good deal of software, and
            // carrel bound no comma at all, so it costs nothing.
            KeyCode::Char(',') => Some(Action::SettingsToggle),
            KeyCode::Char('/') => Some(Action::SearchOpen(Direction::Forward)),
            KeyCode::Char('?') => Some(Action::SearchOpen(Direction::Backward)),
            // F3 is "find next" in a great deal of software and was
            // unbound here, so it costs nothing to honour it.
            KeyCode::F(3) => Some(Action::MatchStep(1)),
            KeyCode::Char('n') => Some(Action::MatchStep(self.take())),
            KeyCode::Char('N') => Some(Action::MatchStep(-self.take())),

            KeyCode::Tab => Some(Action::LinkStep(self.take())),
            KeyCode::BackTab => Some(Action::LinkStep(-self.take())),
            KeyCode::Enter | KeyCode::Right => Some(Action::LinkFollow),
            // The back reflex. `Ctrl-O` is vim's jumplist chord and nobody
            // guesses it; Backspace and Left were both unbound here, so
            // these cost a vim user nothing and hand everyone else the key
            // every browser and file manager has taught them.
            KeyCode::Backspace | KeyCode::Left => Some(Action::Back),
            KeyCode::Char('o') if ctrl => Some(Action::Back),
            KeyCode::Char('o') => Some(Action::OutlineToggle),

            KeyCode::Esc => {
                self.clear();
                Some(Action::Dismiss)
            }
            _ => None,
        }
    }

    /// Forget every pending prefix and count.
    ///
    /// Called on screen transitions: a lone `g` armed on the home screen must
    /// not swallow the reader's first keystroke.
    pub fn reset(&mut self) {
        self.clear();
    }

    /// Home-screen bindings. Telescope's model: filter mode types, normal mode
    /// is vim, and `Ctrl-N`/`Ctrl-P` and the arrows move in both.
    ///
    /// The picker types too — it is an input, so every printable key belongs
    /// to the path and `j`/`k` cannot move; a path like `/home/jay` is
    /// untypeable otherwise. Arrows and `Ctrl-N`/`Ctrl-P` move there.
    pub fn map_home(&mut self, key: KeyEvent, mode: HomeMode) -> Option<Action> {
        // Every mode but Normal is a text input.
        let key = if mode == HomeMode::Normal {
            esc_alias(key)
        } else {
            erase_alias(key)
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // A pending `g` consumes this key, exactly as the reader's map() does —
        // otherwise an abandoned prefix silently eats a later keystroke.
        if self.pending_g {
            self.pending_g = false;
            return match key.code {
                KeyCode::Char('g') if !is_chord(key) => Some(Action::HomeGo(Edge::First)),
                _ => None,
            };
        }

        // The file list binds no letter chord but these: Ctrl-D is a shell
        // user's exit reflex, and as the bare `d` it opened the folder
        // picker. The modes that type add the two erasing chords.
        let bound = if mode == HomeMode::Normal {
            "njpkc"
        } else {
            "njpkcwu"
        };
        if stray_chord(key, bound) {
            return None;
        }

        // Movement and commit work identically in every mode. So does F1 —
        // a function key can open help even while typing into the filter.
        //
        // `Ctrl-J`/`Ctrl-K` are the vim motion for a mode that types: the
        // bare letters have to reach the text (a path like /home/jay is
        // untypeable otherwise), so the reflex gets the modifier instead of
        // being told to go and find the arrow keys. Safe in raw mode —
        // Enter arrives as `\r`/`KeyCode::Enter`, and the `\n` that would
        // collide with Ctrl-J only appears when raw mode is OFF.
        match key.code {
            KeyCode::F(1) => return Some(Action::HelpToggle),
            KeyCode::Char('n' | 'j') if ctrl => return Some(Action::HomeMove(1)),
            KeyCode::Char('p' | 'k') if ctrl => return Some(Action::HomeMove(-1)),
            KeyCode::Char('c') if ctrl => return Some(Action::Quit),
            KeyCode::Down => return Some(Action::HomeMove(1)),
            KeyCode::Up => return Some(Action::HomeMove(-1)),
            KeyCode::Enter => {
                return Some(if mode == HomeMode::Picker {
                    Action::PickerChoose
                } else {
                    Action::HomeOpen
                });
            }
            _ => {}
        }

        if mode != HomeMode::Normal
            && let Some(k) = erase_chord(key)
        {
            return Some(Action::HomeKey(k));
        }
        match mode {
            HomeMode::Picker => match key.code {
                // Two-stage escape, so `Esc` first clears a typed filter and
                // only then closes the overlay. `HomeKey` carries both.
                KeyCode::Esc => Some(Action::HomeKey(SearchKey::Cancel)),
                KeyCode::Char(c) if !is_chord(key) => Some(Action::HomeKey(SearchKey::Char(c))),
                KeyCode::Backspace => Some(Action::HomeKey(SearchKey::Backspace)),
                // Browsing without choosing: into the highlight, or up one.
                // `Tab` is free here — nothing else in the dialog wants it —
                // and the arrows mirror it for whoever reaches for them.
                // (`HomeMove` owns `↑`/`↓` above; these own the sideways pair.)
                KeyCode::Tab | KeyCode::Right => Some(Action::PickerDescend),
                KeyCode::Left => Some(Action::PickerUp),
                _ => None,
            },
            // Typing filters (or edits the content query). There are no
            // plain-letter commands here, which is why `Esc` exists. `Tab`
            // is the exception: in search it reads the hits as a document,
            // and nothing typeable is lost by spending it.
            HomeMode::Filter => match key.code {
                KeyCode::Char(c) if !is_chord(key) => Some(Action::HomeKey(SearchKey::Char(c))),
                KeyCode::Backspace => Some(Action::HomeKey(SearchKey::Backspace)),
                KeyCode::Esc => Some(Action::HomeKey(SearchKey::Cancel)),
                _ => None,
            },
            HomeMode::Search => match key.code {
                KeyCode::Char(c) if !is_chord(key) => Some(Action::HomeKey(SearchKey::Char(c))),
                KeyCode::Backspace => Some(Action::HomeKey(SearchKey::Backspace)),
                KeyCode::Esc => Some(Action::HomeKey(SearchKey::Cancel)),
                KeyCode::Tab => Some(Action::HomeOpenResults),
                _ => None,
            },
            HomeMode::Normal => match key.code {
                KeyCode::Char('j') => Some(Action::HomeMove(1)),
                KeyCode::Char('k') => Some(Action::HomeMove(-1)),
                KeyCode::Char('h') => Some(Action::HelpToggle),
                // `Q` quits outright everywhere else in carrel; on the file
                // list there is nothing to close first, so it is `q` again.
                KeyCode::Char('q' | 'Q') => Some(Action::Quit),
                KeyCode::Char('T') => Some(Action::ThemeCycle),
                KeyCode::Char('H') => Some(Action::HintsToggle),
                KeyCode::Char('d') => Some(Action::PickerOpen),
                // Every file manager's "up one" key, and free here: Normal
                // mode has no text to delete. In the filter and the picker
                // it stays a backspace, which is what it must be.
                KeyCode::Backspace => Some(Action::HomeUp),
                // 1-3 open the continue-reading rows, which are numbered on
                // screen. Normal mode only — in the filter they are characters.
                KeyCode::Char(c @ '1'..='3') => Some(Action::HomeResume(c as usize - '1' as usize)),
                // `/` means "search content" everywhere else in carrel, so
                // it does here too (wave E); `i` remains the filename filter.
                KeyCode::Char(',') => Some(Action::SettingsToggle),
                KeyCode::Char('i') => Some(Action::HomeFilterMode),
                KeyCode::Char('/') => Some(Action::HomeSearchMode),
                // The character a tag is written with, and free here.
                KeyCode::Char('#') => Some(Action::HomeTags),
                KeyCode::Char('s') => Some(Action::HomeSort),
                KeyCode::Char('G') | KeyCode::End => Some(Action::HomeGo(Edge::Last)),
                KeyCode::Home => Some(Action::HomeGo(Edge::First)),
                KeyCode::PageDown => Some(Action::HomePage(1)),
                KeyCode::PageUp => Some(Action::HomePage(-1)),
                KeyCode::Char('g') if !ctrl => {
                    self.pending_g = true;
                    None
                }
                _ => None,
            },
        }
    }

    /// Help-sheet bindings: the outline picker's idiom without the commit —
    /// printable keys narrow the sheet, arrows and Ctrl pairs scroll it,
    /// Esc backs out in two stages.
    ///
    /// The letters belong to the filter, so `j`/`k`/`h`/`q` type rather than
    /// acting; closing is F1 or Esc. Capitals keep the reader jobs the sheet
    /// never stole (`T`/`H`/`B` act through `update`'s early interceptors
    /// exactly as they do today), and the filter is case-insensitive, so
    /// nothing is lost by spending them. `Q` still quits outright.
    #[must_use]
    pub fn map_lightbox(key: KeyEvent) -> Option<Action> {
        let key = esc_alias(key);
        if stray_chord(key, "c") {
            return None;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => Some(Action::Dismiss),
            KeyCode::Char('[') | KeyCode::Left => Some(Action::ImageStep(-1)),
            KeyCode::Char(']') | KeyCode::Right => Some(Action::ImageStep(1)),
            KeyCode::Char('Q') => Some(Action::Quit),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(Action::Quit)
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn map_help(key: KeyEvent) -> Option<Action> {
        let key = erase_alias(key);
        if let Some(k) = erase_chord(key) {
            return Some(Action::HelpKey(k));
        }
        if stray_chord(key, "cnjpk") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Char('Q') => Some(Action::Quit),
            KeyCode::F(1) => Some(Action::HelpToggle),
            KeyCode::Char('T') => Some(Action::ThemeCycle),
            KeyCode::Char('H') => Some(Action::HintsToggle),
            KeyCode::Char('B') => Some(Action::BreadcrumbToggle),
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::Scroll(Span::Line, 1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::Scroll(Span::Line, -1)),
            KeyCode::Down => Some(Action::Scroll(Span::Line, 1)),
            KeyCode::Up => Some(Action::Scroll(Span::Line, -1)),
            KeyCode::PageDown => Some(Action::Scroll(Span::Page, 1)),
            KeyCode::PageUp => Some(Action::Scroll(Span::Page, -1)),
            KeyCode::Home => Some(Action::GoToStart),
            KeyCode::Char(c) if !is_chord(key) => Some(Action::HelpKey(SearchKey::Char(c))),
            KeyCode::Backspace => Some(Action::HelpKey(SearchKey::Backspace)),
            KeyCode::Esc => Some(Action::HelpKey(SearchKey::Cancel)),
            _ => None,
        }
    }

    /// Backlinks-pane bindings. A short list of files: move, open, close.
    /// No filter, so the letters stay free — `L` closes it the way it opened.
    #[must_use]
    pub fn map_backlinks(key: KeyEvent) -> Option<Action> {
        let key = esc_alias(key);
        if stray_chord(key, "njpkc") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::BacklinksMove(1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::BacklinksMove(-1)),
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Char('j') | KeyCode::Down => Some(Action::BacklinksMove(1)),
            KeyCode::Char('k') | KeyCode::Up => Some(Action::BacklinksMove(-1)),
            KeyCode::Enter => Some(Action::BacklinksOpen),
            KeyCode::Char('L' | 'q') | KeyCode::Esc => Some(Action::BacklinksToggle),
            _ => None,
        }
    }

    /// Forward-links bindings — the backlinks pane's mirror, so the two
    /// feel like one pane read in either direction.
    #[must_use]
    pub fn map_forward(key: KeyEvent) -> Option<Action> {
        let key = esc_alias(key);
        if stray_chord(key, "njpkc") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::ForwardMove(1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::ForwardMove(-1)),
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Char('j') | KeyCode::Down => Some(Action::ForwardMove(1)),
            KeyCode::Char('k') | KeyCode::Up => Some(Action::ForwardMove(-1)),
            KeyCode::Enter => Some(Action::ForwardOpen),
            KeyCode::Char('l' | 'q') | KeyCode::Esc => Some(Action::ForwardToggle),
            _ => None,
        }
    }

    /// Bookmark-list bindings: the same short list shape as the link panes.
    #[must_use]
    pub fn map_marks(key: KeyEvent) -> Option<Action> {
        let key = esc_alias(key);
        if stray_chord(key, "njpkc") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::MarkListMove(1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::MarkListMove(-1)),
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Char('j') | KeyCode::Down => Some(Action::MarkListMove(1)),
            KeyCode::Char('k') | KeyCode::Up => Some(Action::MarkListMove(-1)),
            KeyCode::Enter => Some(Action::MarkListJump),
            // `q` too, as the man page says and every other list pane does.
            KeyCode::Char('"' | '\'' | 'q') | KeyCode::Esc => Some(Action::MarkListToggle),
            _ => None,
        }
    }

    /// Information-card bindings. The card is a pane like the link panes,
    /// so it owns the keys the way they do: the motion keys scroll the card,
    /// `I` closes it the way it opened, and so do `q` and Esc — `q` used to
    /// fall through to the reader and quit the program from under the card,
    /// and Esc did nothing at all.
    ///
    /// It scrolls with the reader's own vocabulary — lines, half pages,
    /// pages, top and bottom — since it has no filter to type into. `g` is
    /// one press here, not the reader's `gg`: this map keeps no pending key,
    /// and on a card there is nothing else for `g` to begin.
    #[must_use]
    pub fn map_info(key: KeyEvent) -> Option<Action> {
        let key = esc_alias(key);
        if stray_chord(key, "njpkcdufb") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::Scroll(Span::Line, 1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::Scroll(Span::Line, -1)),
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Char('d') if ctrl => Some(Action::Scroll(Span::HalfPage, 1)),
            KeyCode::Char('u') if ctrl => Some(Action::Scroll(Span::HalfPage, -1)),
            KeyCode::Char('f') if ctrl => Some(Action::Scroll(Span::Page, 1)),
            KeyCode::Char('g') | KeyCode::Home => Some(Action::GoToStart),
            KeyCode::Char('G') | KeyCode::End => Some(Action::GoToEnd),
            KeyCode::Char('j') | KeyCode::Down => Some(Action::Scroll(Span::Line, 1)),
            KeyCode::Char('k') | KeyCode::Up => Some(Action::Scroll(Span::Line, -1)),
            KeyCode::Char(' ') | KeyCode::PageDown => Some(Action::Scroll(Span::Page, 1)),
            KeyCode::Char('b') | KeyCode::PageUp => Some(Action::Scroll(Span::Page, -1)),
            KeyCode::Char('I' | 'q') | KeyCode::Esc => Some(Action::InfoToggle),
            KeyCode::Char('Q') => Some(Action::Quit),
            _ => None,
        }
    }

    /// Settings-pane bindings: the bookmark pane's idiom — arrows move,
    /// Enter changes the highlighted row, and the row's own sign keys nudge
    /// it either way, which is what the text width needs and the booleans
    /// do not mind.
    #[must_use]
    pub fn map_settings(key: KeyEvent) -> Option<Action> {
        let key = esc_alias(key);
        if stray_chord(key, "njpkc") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::SettingsMove(1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::SettingsMove(-1)),
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Char('j') | KeyCode::Down => Some(Action::SettingsMove(1)),
            KeyCode::Char('k') | KeyCode::Up => Some(Action::SettingsMove(-1)),
            // Enter is "change this" (and a click is the same): the next
            // value, starting over after the last. The sign keys and the
            // arrows are "more" and "less", and stop at the ends.
            KeyCode::Enter | KeyCode::Char(' ') => Some(Action::SettingsAdjust(1)),
            KeyCode::Char('+' | '=') | KeyCode::Right => Some(Action::SettingsAdjust(2)),
            KeyCode::Char('-' | '_') | KeyCode::Left => Some(Action::SettingsAdjust(-1)),
            KeyCode::Char(',' | 'q') | KeyCode::Esc => Some(Action::SettingsToggle),
            _ => None,
        }
    }

    /// Outline-picker bindings: the home screen's idiom exactly — printable
    /// keys type, arrows and Ctrl-N/P move, Enter commits, Esc backs out.
    #[must_use]
    pub fn map_outline(key: KeyEvent) -> Option<Action> {
        let key = erase_alias(key);
        if let Some(k) = erase_chord(key) {
            return Some(Action::OutlineKey(k));
        }
        if stray_chord(key, "njpkc") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            // Ctrl-J/Ctrl-K for the same reason as `map_home`: the outline
            // filter types, so the bare letters belong to the text.
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::OutlineMove(1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::OutlineMove(-1)),
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            KeyCode::Down => Some(Action::OutlineMove(1)),
            KeyCode::Up => Some(Action::OutlineMove(-1)),
            KeyCode::Enter => Some(Action::OutlineJump),
            KeyCode::Char(c) if !is_chord(key) => Some(Action::OutlineKey(SearchKey::Char(c))),
            KeyCode::Backspace => Some(Action::OutlineKey(SearchKey::Backspace)),
            KeyCode::Esc => Some(Action::OutlineKey(SearchKey::Cancel)),
            _ => None,
        }
    }

    fn map_search(key: KeyEvent) -> Option<Action> {
        let key = erase_alias(key);
        // Ctrl-C first, and BEFORE the `Char(c)` arm: raw mode clears ISIG, so
        // the terminal generates no SIGINT and this is the only place the
        // reflex can be honoured. Every other dispatcher already carries it;
        // this one did not, and the modifier was never inspected — so Ctrl-C
        // typed a literal `c` into the query and the user's universal escape
        // did nothing visible.
        if stray_chord(key, "cwu") {
            return None;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Some(Action::Quit);
        }
        if let Some(k) = erase_chord(key) {
            return Some(Action::SearchKey(k));
        }
        let k = match key.code {
            KeyCode::Up => SearchKey::Recall(Direction::Backward),
            KeyCode::Down => SearchKey::Recall(Direction::Forward),
            KeyCode::Char(c) if !is_chord(key) => SearchKey::Char(c),
            KeyCode::Backspace => SearchKey::Backspace,
            KeyCode::Enter => SearchKey::Accept,
            KeyCode::Esc => SearchKey::Cancel,
            _ => return None,
        };
        Some(Action::SearchKey(k))
    }

    /// Menu bindings. Deliberately four keys and no more (spec §3.2): a menu
    /// is a short list you are looking at, so anything beyond moving,
    /// choosing and leaving is a key that does something invisible.
    #[must_use]
    pub fn map_menu(key: KeyEvent) -> Option<Action> {
        let key = esc_alias(key);
        if stray_chord(key, "cnjpk") {
            return None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c') if ctrl => Some(Action::Quit),
            // The Ctrl pair works here for the same reason it works in the
            // pickers: a hand that never leaves the home row.
            KeyCode::Char('n' | 'j') if ctrl => Some(Action::MenuMove(1)),
            KeyCode::Char('p' | 'k') if ctrl => Some(Action::MenuMove(-1)),
            KeyCode::Down => Some(Action::MenuMove(1)),
            KeyCode::Up => Some(Action::MenuMove(-1)),
            KeyCode::Enter => Some(Action::MenuChoose),
            // `q` closes every other pane carrel has, so it closes this one
            // too. Esc is the menu convention; `q` is carrel's, and a reader
            // who has learned one should not be trapped by the other.
            KeyCode::Char('q') | KeyCode::Esc => Some(Action::MenuClose),
            _ => None,
        }
    }
}

/// The key presses a help row's FIRST key is, or `None` for a row that
/// describes a gesture or states a fact rather than naming a key.
///
/// The help sheet is a list of things carrel does with the key that does
/// each. A reader who does not know the keys is looking at exactly the list
/// of things they wanted — so a click on a row does the thing. This is the
/// translation from what the row prints to what the keyboard would send.
#[must_use]
pub fn help_row_keys(key: &str) -> Option<Vec<KeyEvent>> {
    let press = |code: KeyCode, mods: KeyModifiers| KeyEvent::new(code, mods);
    let plain = |code: KeyCode| vec![press(code, KeyModifiers::NONE)];
    let token = key.split_whitespace().next()?;
    // A row of several words that are not keys is a sentence: "how it
    // works", "click a tag". Its first word decides.
    let named = match token {
        "Space" => Some(KeyCode::Char(' ')),
        "Enter" => Some(KeyCode::Enter),
        "Esc" => Some(KeyCode::Esc),
        "Tab" => Some(KeyCode::Tab),
        "Backspace" => Some(KeyCode::Backspace),
        "Home" => Some(KeyCode::Home),
        "End" => Some(KeyCode::End),
        "PgDn" => Some(KeyCode::PageDown),
        "PgUp" => Some(KeyCode::PageUp),
        "↓" => Some(KeyCode::Down),
        "↑" => Some(KeyCode::Up),
        "←" => Some(KeyCode::Left),
        "→" => Some(KeyCode::Right),
        "F1" => Some(KeyCode::F(1)),
        "F3" => Some(KeyCode::F(3)),
        _ => None,
    };
    if let Some(code) = named {
        return Some(plain(code));
    }
    if let Some(rest) = token.strip_prefix("Ctrl-") {
        // `Ctrl-N/P` names two; the first is the row's key.
        let c = rest.chars().next()?.to_ascii_lowercase();
        return Some(vec![press(KeyCode::Char(c), KeyModifiers::CONTROL)]);
    }
    if let Some(rest) = token.strip_prefix("Shift-") {
        let code = match rest {
            "Tab" => KeyCode::BackTab,
            "←" => KeyCode::Left,
            "→" => KeyCode::Right,
            _ => return None,
        };
        return Some(vec![press(code, KeyModifiers::SHIFT)]);
    }
    let chars: Vec<char> = token.chars().collect();
    match chars.as_slice() {
        // One character is a key.
        [c] => Some(plain(KeyCode::Char(*c))),
        // Two are a key only after a prefix: `gg`, `zz`, `za`, `zM`.
        [p @ ('g' | 'z'), c] => Some(vec![
            press(KeyCode::Char(*p), KeyModifiers::NONE),
            press(KeyCode::Char(*c), KeyModifiers::NONE),
        ]),
        // Anything longer is a word — `drag`, `click`, `42G` (an example
        // of a count, not a key to press).
        _ => None,
    }
}

/// What clicking a help row does: the action its first key maps to, through
/// the same dispatcher a real key press goes through. The help tables carry
/// the answer as their third column ([`HelpRow`](crate::keymap::HelpRow)); this is the oracle the
/// test `every_help_row_runs_what_its_key_does` holds that column to.
#[must_use]
pub fn help_row_action(key: &str, home: bool) -> Option<Action> {
    // A row whose first word is not a key is a sentence, all of it:
    // `click a tag` must not be read as the key `a`.
    help_row_keys(key)?;
    // Otherwise, the first key of the row that does something HERE. Usually
    // the first one written; `← Backspace` on the file list is the
    // exception that makes this a search — `←` belongs to the folder
    // browser, and `Backspace` is the one that goes up a folder.
    for (at, _) in key
        .match_indices(|c: char| !c.is_whitespace())
        .filter(|(i, _)| *i == 0 || key[..*i].ends_with(char::is_whitespace))
    {
        let Some(presses) = help_row_keys(&key[at..]) else {
            continue;
        };
        let mut keys = Keys::new();
        let mut action = None;
        for press in presses {
            action = if home {
                keys.map_home(press, HomeMode::Normal)
            } else {
                keys.map(press, false)
            };
        }
        if action.is_some() {
            return action;
        }
    }
    None
}

/// The scrollbar thumb's `(top, len)` in bar rows.
///
/// Carrel paints its own scrollbar from this same function, so the grabbed
/// thumb and the painted thumb cannot disagree — the earlier attempt mirrored
/// ratatui's widget arithmetic and still fought it. The position map is
/// deliberately end-anchored: at `max_scroll` the thumb touches the bottom of
/// the bar, because a thumb that stops short reads as "you are not at the
/// end" to someone who is.
#[must_use]
pub fn thumb_geometry(text_h: u16, total_rows: u32, scroll_row: u32) -> (u16, u16) {
    if text_h == 0 || u32::from(text_h) >= total_rows {
        return (0, text_h);
    }
    let h = f64::from(text_h);
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let len = ((h * h / f64::from(total_rows)).round() as u16).clamp(1, text_h);
    let track = text_h - len;
    let max_scroll = total_rows - u32::from(text_h);
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let top = ((f64::from(scroll_row) / f64::from(max_scroll)) * f64::from(track)).round() as u16;
    (top.min(track), len)
}

/// Where a grabbed thumb puts the document: the exact inverse of
/// [`thumb_geometry`]'s position map, clamped to the scrollable range.
///
/// `grab_offset` is where within the thumb the pointer took hold; preserving
/// it is what makes a drag track the hand instead of snapping the thumb's
/// top edge to the pointer — the difference between smooth and jarring.
#[must_use]
pub fn drag_target(
    pointer_y: u16,
    grab_offset: u16,
    text_h: u16,
    total_rows: u32,
    max_scroll: u32,
) -> u32 {
    let (_, len) = thumb_geometry(text_h, total_rows, 0);
    let track = text_h.saturating_sub(len);
    if track == 0 {
        return 0;
    }
    let new_top = pointer_y.saturating_sub(grab_offset).min(track);
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    let row = ((f64::from(new_top) / f64::from(track)) * f64::from(max_scroll)).round() as u32;
    row.min(max_scroll)
}

/// Whether `key` is a Ctrl or Alt chord: a command or nothing, never text.
///
/// Every filter and prompt matched `Char(c)` without looking at modifiers,
/// so Ctrl-D in the home search typed a `d` and Alt-x typed an `x`. Shift
/// is not a chord — it is how capitals arrive.
fn is_chord(key: KeyEvent) -> bool {
    key.modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

/// The letters the reader binds with Ctrl: quit or copy, the six scroll
/// chords, and vim's way back.
const READER_CHORDS: &str = "cdufbeyo";

/// Whether `key` is a Ctrl or Alt chord on a character that the map asking
/// does not bind: with Alt held at all (carrel binds no Alt chord), or on a
/// character outside `bound`, the letters that map gives a Ctrl meaning.
///
/// Such a key does nothing. The maps match the character and only some arms
/// look at the modifier, so a chord nobody bound used to act as its bare
/// letter: Ctrl-D on the file list opened the folder picker (a shell user's
/// exit reflex), Ctrl-T in the reader switched the table view, Alt-Q closed
/// the document. Only character keys: Alt-Enter and Ctrl-Left stay what
/// Enter and Left are.
fn stray_chord(key: KeyEvent, bound: &str) -> bool {
    let KeyCode::Char(c) = key.code else {
        return false;
    };
    is_chord(key) && (key.modifiers.contains(KeyModifiers::ALT) || !bound.contains(c))
}

/// An Alt chord on a character, read as the Esc it most likely was — for the
/// maps where letters type nothing.
///
/// A terminal sends Alt-j as `ESC j`, so Esc then `j` arriving in one read
/// IS Alt-j to crossterm. Since unbound chords became inert (2026-11-21) a
/// fast Esc-then-letter on a slow link lost both keys; carrel binds no Alt
/// chord, so the Esc is the half worth keeping (owner decision, 2026-12-08).
/// Never in an input that types: there the letter was text, and a Cancel
/// would throw away what the reader typed before it.
fn esc_alias(key: KeyEvent) -> KeyEvent {
    if matches!(key.code, KeyCode::Char(_))
        && key.modifiers.contains(KeyModifiers::ALT)
        && !key.modifiers.contains(KeyModifiers::CONTROL)
    {
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)
    } else {
        key
    }
}

/// Ctrl-H as the Backspace it is, for the inputs that type.
///
/// crossterm maps only 0x7F to Backspace; 0x08 — what terminals and ssh
/// setups configured for `^H` send, and Ctrl+Backspace in many terminals —
/// arrives as Ctrl+h. Once [`is_chord`] stopped it typing an `h`, it did
/// nothing at all, and those readers could not erase a filter. Text inputs
/// only: elsewhere Backspace means Back, and Ctrl-H must not start to.
fn erase_alias(key: KeyEvent) -> KeyEvent {
    if key.code == KeyCode::Char('h')
        && key.modifiers.contains(KeyModifiers::CONTROL)
        && !key.modifiers.contains(KeyModifiers::ALT)
    {
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)
    } else {
        key
    }
}

/// Ctrl-W and Ctrl-U, the two erasing chords every terminal input knows:
/// the word before the cursor, and the whole line. Text inputs only —
/// in the reader Ctrl-U is half a page up, and stays that.
///
/// Before these, [`is_chord`] made both do nothing in every carrel input,
/// so a reader whose hands type Ctrl-W after a wrong word got silence and
/// had to hold Backspace instead.
fn erase_chord(key: KeyEvent) -> Option<SearchKey> {
    if !key.modifiers.contains(KeyModifiers::CONTROL) || key.modifiers.contains(KeyModifiers::ALT) {
        return None;
    }
    match key.code {
        KeyCode::Char('w') => Some(SearchKey::DeleteWord),
        KeyCode::Char('u') => Some(SearchKey::Clear),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::keymap::*;
    #[test]
    fn ctrl_c_quits_from_every_dispatcher() {
        // Raw mode clears ISIG, so the terminal never generates SIGINT and a
        // dispatcher that does not handle Ctrl-C leaves the user's universal
        // escape doing nothing. `map_search` was the one that did not: it
        // matched `Char(c)` without inspecting the modifier, so Ctrl-C typed
        // a literal `c` into the query.
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        let mut keys = Keys::new();
        let dispatchers: [(&str, Option<Action>); 7] = [
            ("map", keys.map(ctrl_c, false)),
            ("map (searching)", Keys::map_search(ctrl_c)),
            (
                "map_home",
                keys.map_home(ctrl_c, crate::home::HomeMode::Normal),
            ),
            ("map_backlinks", Keys::map_backlinks(ctrl_c)),
            ("map_forward", Keys::map_forward(ctrl_c)),
            ("map_marks", Keys::map_marks(ctrl_c)),
            ("map_outline", Keys::map_outline(ctrl_c)),
        ];
        for (name, got) in dispatchers {
            assert_eq!(got, Some(Action::Quit), "Ctrl-C must quit from {name}");
        }
    }

    /// A chord is a command or nothing — never text. Every text input
    /// matched `Char(c)` without looking at the modifiers, so Ctrl-D typed
    /// into the home search showed `search: held`, and Alt-x typed an `x`.
    #[test]
    fn ctrl_h_erases_in_every_text_input() {
        // crossterm reads only 0x7F as Backspace; 0x08 arrives as Ctrl+h.
        // Terminals and ssh setups that send ^H for Backspace — and
        // Ctrl+Backspace in many terminals — could not erase at all once
        // chords stopped typing.
        use crate::home::HomeMode;
        let ctrl_h = KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL);
        let mut keys = Keys::new();
        let back = Some(Action::HomeKey(SearchKey::Backspace));
        assert_eq!(keys.map_home(ctrl_h, HomeMode::Filter), back);
        assert_eq!(keys.map_home(ctrl_h, HomeMode::Search), back);
        assert_eq!(keys.map_home(ctrl_h, HomeMode::Picker), back);
        assert_eq!(
            keys.map(ctrl_h, true),
            Some(Action::SearchKey(SearchKey::Backspace))
        );
        assert_eq!(
            Keys::map_help(ctrl_h),
            Some(Action::HelpKey(SearchKey::Backspace))
        );
        assert_eq!(
            Keys::map_outline(ctrl_h),
            Some(Action::OutlineKey(SearchKey::Backspace))
        );
        assert_eq!(
            Keys::map_notes(ctrl_h, true),
            Some(Action::NoteInput(crate::action::NoteKey::Backspace))
        );
        // Only where text is typed: elsewhere Ctrl-H keeps its old meaning
        // (none), and never becomes Backspace's Back or folder-up.
        assert_ne!(keys.map(ctrl_h, false), Some(Action::Back));
        assert_ne!(
            keys.map_home(ctrl_h, HomeMode::Normal),
            Some(Action::HomeUp)
        );
    }

    /// Ctrl-W and Ctrl-U erase in all seven text inputs, and only there:
    /// the reader keeps Ctrl-U as half a page up, and the file list's
    /// normal mode, which types nothing, gains no meaning for either.
    #[test]
    fn ctrl_w_and_ctrl_u_erase_in_every_text_input_and_nowhere_else() {
        use crate::action::NoteKey;
        use crate::home::HomeMode;
        let chord = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        let mut keys = Keys::new();
        for (c, k, note) in [
            ('w', SearchKey::DeleteWord, NoteKey::DeleteWord),
            ('u', SearchKey::Clear, NoteKey::DeleteToLineStart),
        ] {
            let key = chord(c);
            for mode in [HomeMode::Filter, HomeMode::Search, HomeMode::Picker] {
                assert_eq!(
                    keys.map_home(key, mode),
                    Some(Action::HomeKey(k)),
                    "{mode:?}"
                );
            }
            assert_eq!(keys.map(key, true), Some(Action::SearchKey(k)));
            assert_eq!(Keys::map_help(key), Some(Action::HelpKey(k)));
            assert_eq!(Keys::map_outline(key), Some(Action::OutlineKey(k)));
            assert_eq!(Keys::map_notes(key, true), Some(Action::NoteInput(note)));
            // Alt on top is not the chord: it stays nothing, never text.
            let alt = KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL | KeyModifiers::ALT);
            assert_eq!(Keys::map_help(alt), None);
            // Not in the notes LIST, which types nothing.
            assert_eq!(Keys::map_notes(key, false), None);
        }
        assert_eq!(
            keys.map(chord('u'), false),
            Some(Action::Scroll(Span::HalfPage, -1)),
            "the reader's Ctrl-U is untouched"
        );
        assert_eq!(keys.map_home(chord('w'), HomeMode::Normal), None);
        assert_eq!(keys.map_home(chord('u'), HomeMode::Normal), None);
    }

    /// A chord nobody bound does nothing, in every map. The maps match the
    /// character and only some arms look at the modifier, so Ctrl-D on the
    /// file list opened the folder picker, Ctrl-T in the reader switched
    /// the table view and Alt-Q closed the document.
    #[test]
    fn an_unbound_chord_does_nothing_in_any_map() {
        use crate::home::HomeMode;
        type Map = Box<dyn Fn(KeyEvent) -> Option<Action>>;
        let home = |mode| -> Map { Box::new(move |k| Keys::new().map_home(k, mode)) };
        // Each map with the letters it binds with Ctrl, and nothing else.
        let maps: Vec<(&str, &str, Map)> = vec![
            (
                "reader",
                "cdufbeyo",
                Box::new(|k| Keys::new().map(k, false)),
            ),
            (
                "reader search",
                "chwu",
                Box::new(|k| Keys::new().map(k, true)),
            ),
            ("file list", "njpkc", home(HomeMode::Normal)),
            ("file filter", "njpkchwu", home(HomeMode::Filter)),
            ("file search", "njpkchwu", home(HomeMode::Search)),
            ("folder picker", "njpkchwu", home(HomeMode::Picker)),
            ("help", "njpkchwu", Box::new(Keys::map_help)),
            ("outline", "njpkchwu", Box::new(Keys::map_outline)),
            ("backlinks", "njpkc", Box::new(Keys::map_backlinks)),
            ("links", "njpkc", Box::new(Keys::map_forward)),
            ("bookmarks", "njpkc", Box::new(Keys::map_marks)),
            ("info", "njpkcdufb", Box::new(Keys::map_info)),
            ("settings", "njpkc", Box::new(Keys::map_settings)),
            ("menu", "njpkc", Box::new(Keys::map_menu)),
            ("lightbox", "c", Box::new(Keys::map_lightbox)),
            ("notes list", "c", Box::new(|k| Keys::map_notes(k, false))),
            (
                "note draft",
                "csjhwu",
                Box::new(|k| Keys::map_notes(k, true)),
            ),
        ];
        let ctrl = KeyModifiers::CONTROL;
        let alt = KeyModifiers::ALT;
        let shift = KeyModifiers::SHIFT;
        // The maps where letters type: an Alt chord there is still nothing.
        let typing = [
            "reader search",
            "file filter",
            "file search",
            "folder picker",
            "help",
            "outline",
            "note draft",
        ];
        for (name, bound, map) in &maps {
            let esc = map(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            for c in (' '..='~').filter(char::is_ascii_graphic).chain([' ']) {
                for mods in [ctrl, alt, ctrl | alt, ctrl | shift, alt | shift] {
                    let got = map(KeyEvent::new(KeyCode::Char(c), mods));
                    // Esc and a letter typed fast arrive as one Alt chord
                    // (owner decision, 2026-12-08): where letters type
                    // nothing, it is the Esc alone.
                    if !typing.contains(name) && mods.contains(alt) && !mods.contains(ctrl) {
                        assert_eq!(got, esc, "{mods:?}+{c:?} in the {name} is Esc");
                        continue;
                    }
                    let is_bound = !mods.contains(alt) && bound.contains(c);
                    assert_eq!(
                        got.is_some(),
                        is_bound,
                        "{mods:?}+{c:?} in the {name}: {got:?}"
                    );
                }
            }
            // A pending prefix does not make a chord its letter either.
        }
        for c in ['g', 'z', 'a', 't', 'M', 'R'] {
            for first in ['g', 'z'] {
                let mut keys = Keys::new();
                assert_eq!(keys.map(k(first), false), None);
                let got = keys.map(KeyEvent::new(KeyCode::Char(c), ctrl), false);
                assert_eq!(got, None, "{first} then Ctrl-{c}");
                let mut keys = Keys::new();
                assert_eq!(keys.map_home(k('g'), HomeMode::Normal), None);
                let got = keys.map_home(KeyEvent::new(KeyCode::Char(c), alt), HomeMode::Normal);
                assert_eq!(got, None, "g then Alt-{c} on the file list");
            }
        }
        // Only character keys: a modifier on Enter or an arrow changes nothing.
        let mut keys = Keys::new();
        assert_eq!(
            keys.map(KeyEvent::new(KeyCode::Enter, alt), false),
            Some(Action::LinkFollow)
        );
        // And the bare letters are what they were.
        assert_eq!(keys.map(k('t'), false), Some(Action::TableToggle));
        assert_eq!(
            keys.map_home(k('d'), HomeMode::Normal),
            Some(Action::PickerOpen)
        );
    }

    #[test]
    fn no_ctrl_or_alt_chord_types_into_a_text_input() {
        use crate::home::HomeMode;
        let typed = |a: &Option<Action>| {
            matches!(
                a,
                Some(
                    Action::HomeKey(SearchKey::Char(_))
                        | Action::HelpKey(SearchKey::Char(_))
                        | Action::OutlineKey(SearchKey::Char(_))
                        | Action::SearchKey(SearchKey::Char(_))
                        | Action::NoteInput(crate::action::NoteKey::Char(_))
                )
            )
        };
        let mut keys = Keys::new();
        for mods in [
            KeyModifiers::CONTROL,
            KeyModifiers::ALT,
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ] {
            for c in ('a'..='z').chain(['D', '/', ' ']) {
                let key = KeyEvent::new(KeyCode::Char(c), mods);
                let got = [
                    ("home filter", keys.map_home(key, HomeMode::Filter)),
                    ("home search", keys.map_home(key, HomeMode::Search)),
                    ("picker", keys.map_home(key, HomeMode::Picker)),
                    ("reader search", Keys::map_search(key)),
                    ("help filter", Keys::map_help(key)),
                    ("outline filter", Keys::map_outline(key)),
                    ("note draft", Keys::map_notes(key, true)),
                ];
                for (name, a) in got {
                    assert!(!typed(&a), "{mods:?}+{c} typed into the {name}: {a:?}");
                }
            }
        }
        // Shift is how capitals are typed, and must keep typing.
        let shift_a = KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT);
        assert_eq!(
            Keys::map_search(shift_a),
            Some(Action::SearchKey(SearchKey::Char('A')))
        );
    }

    use super::*;

    fn k(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }
    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }
    fn code(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn seq(keys: &[KeyEvent]) -> Vec<Action> {
        let mut m = Keys::new();
        keys.iter().filter_map(|e| m.map(*e, false)).collect()
    }

    #[test]
    fn j_scrolls_one_line() {
        assert_eq!(seq(&[k('j')]), vec![Action::Scroll(Span::Line, 1)]);
    }

    #[test]
    fn a_count_multiplies_the_motion() {
        assert_eq!(
            seq(&[k('1'), k('0'), k('j')]),
            vec![Action::Scroll(Span::Line, 10)]
        );
    }

    #[test]
    fn the_count_resets_after_it_is_consumed() {
        assert_eq!(
            seq(&[k('3'), k('j'), k('j')]),
            vec![Action::Scroll(Span::Line, 3), Action::Scroll(Span::Line, 1)],
        );
    }

    #[test]
    fn a_leading_zero_is_not_a_count() {
        assert_eq!(seq(&[k('0'), k('j')]), vec![Action::Scroll(Span::Line, 1)]);
    }

    #[test]
    fn gg_goes_to_the_start_and_takes_two_keys() {
        assert_eq!(seq(&[k('g')]), vec![]);
        assert_eq!(seq(&[k('g'), k('g')]), vec![Action::GoToStart]);
    }

    #[test]
    fn capital_g_goes_to_the_end_but_to_a_row_with_a_count() {
        assert_eq!(seq(&[k('G')]), vec![Action::GoToEnd]);
        // Users count from 1, the row index from 0.
        assert_eq!(seq(&[k('4'), k('2'), k('G')]), vec![Action::GoToRow(41)]);
    }

    #[test]
    fn ctrl_d_and_ctrl_u_are_half_pages() {
        assert_eq!(
            seq(&[ctrl('d'), ctrl('u')]),
            vec![
                Action::Scroll(Span::HalfPage, 1),
                Action::Scroll(Span::HalfPage, -1)
            ],
        );
    }

    #[test]
    fn ctrl_b_is_a_page_not_the_plain_b_binding() {
        assert_eq!(seq(&[ctrl('b')]), vec![Action::Scroll(Span::Page, -1)]);
    }

    #[test]
    fn z_prefixed_keys_position_the_current_match() {
        assert_eq!(
            seq(&[k('z'), k('z')]),
            vec![Action::Recenter(Where::Middle)]
        );
        assert_eq!(seq(&[k('z'), k('t')]), vec![Action::Recenter(Where::Top)]);
        assert_eq!(
            seq(&[k('z'), k('b')]),
            vec![Action::Recenter(Where::Bottom)]
        );
    }

    #[test]
    fn esc_clears_a_pending_count() {
        let mut m = Keys::new();
        m.map(k('9'), false);
        m.map(code(KeyCode::Esc), false);
        assert_eq!(m.map(k('j'), false), Some(Action::Scroll(Span::Line, 1)));
    }

    #[test]
    fn search_mode_sends_characters_to_the_prompt() {
        let mut m = Keys::new();
        assert_eq!(
            m.map(k('j'), true),
            Some(Action::SearchKey(SearchKey::Char('j')))
        );
        assert_eq!(
            m.map(code(KeyCode::Enter), true),
            Some(Action::SearchKey(SearchKey::Accept)),
        );
    }

    #[test]
    fn home_filter_mode_sends_printable_characters_to_the_filter() {
        let mut m = Keys::new();
        assert_eq!(
            m.map_home(k('j'), HomeMode::Filter),
            Some(Action::HomeKey(SearchKey::Char('j'))),
        );
    }

    #[test]
    fn home_normal_mode_uses_vim_keys() {
        let mut m = Keys::new();
        assert_eq!(
            m.map_home(k('j'), HomeMode::Normal),
            Some(Action::HomeMove(1))
        );
        assert_eq!(
            m.map_home(k('d'), HomeMode::Normal),
            Some(Action::PickerOpen)
        );
        assert_eq!(m.map_home(k('q'), HomeMode::Normal), Some(Action::Quit));
        // `Q` quits outright everywhere; the file list must not be the one
        // screen where it silently does nothing. While typing it is a letter.
        assert_eq!(m.map_home(k('Q'), HomeMode::Normal), Some(Action::Quit));
        assert_eq!(
            m.map_home(k('Q'), HomeMode::Filter),
            Some(Action::HomeKey(SearchKey::Char('Q')))
        );
        assert_eq!(m.map_home(k('g'), HomeMode::Normal), None, "gg is two keys");
        assert_eq!(
            m.map_home(k('g'), HomeMode::Normal),
            Some(Action::HomeGo(Edge::First)),
        );
    }

    #[test]
    fn ctrl_n_and_p_move_in_both_home_modes() {
        let mut m = Keys::new();
        assert_eq!(
            m.map_home(ctrl('n'), HomeMode::Filter),
            Some(Action::HomeMove(1))
        );
        assert_eq!(
            m.map_home(ctrl('p'), HomeMode::Normal),
            Some(Action::HomeMove(-1))
        );
    }

    #[test]
    fn enter_opens_a_file_but_chooses_a_root_in_the_picker() {
        let mut m = Keys::new();
        assert_eq!(
            m.map_home(code(KeyCode::Enter), HomeMode::Filter),
            Some(Action::HomeOpen)
        );
        assert_eq!(
            m.map_home(code(KeyCode::Enter), HomeMode::Picker),
            Some(Action::PickerChoose),
        );
    }

    /// The cost of making the picker an input: `j`/`k` had to stop moving,
    /// because a path like `/home/jay` is untypeable if they do. `Ctrl-J` and
    /// `Ctrl-K` are the vim reflex redirected rather than removed — and they
    /// must NOT be confused with Enter, which is `\r` in raw mode.
    #[test]
    fn ctrl_j_and_ctrl_k_move_wherever_typing_owns_the_letters() {
        let mut m = Keys::new();
        for mode in [
            HomeMode::Picker,
            HomeMode::Filter,
            HomeMode::Search,
            HomeMode::Normal,
        ] {
            assert_eq!(
                m.map_home(ctrl('j'), mode),
                Some(Action::HomeMove(1)),
                "{mode:?}"
            );
            assert_eq!(
                m.map_home(ctrl('k'), mode),
                Some(Action::HomeMove(-1)),
                "{mode:?}"
            );
            assert_eq!(
                m.map_home(code(KeyCode::Enter), mode),
                Some(if mode == HomeMode::Picker {
                    Action::PickerChoose
                } else {
                    Action::HomeOpen
                }),
                "Ctrl-J must not have eaten Enter in {mode:?}"
            );
        }
        // The outline picker types too, so it gets the same pair.
        assert_eq!(Keys::map_outline(ctrl('j')), Some(Action::OutlineMove(1)),);
        assert_eq!(Keys::map_outline(ctrl('k')), Some(Action::OutlineMove(-1)),);
        assert_eq!(
            Keys::map_outline(code(KeyCode::Enter)),
            Some(Action::OutlineJump),
        );
    }

    #[test]
    fn every_letter_types_into_the_picker_path_and_arrows_move() {
        let mut m = Keys::new();
        // The picker is an input, so vim keys belong to the path — otherwise
        // /home/jay is untypeable, its j stolen by movement.
        assert_eq!(
            m.map_home(k('j'), HomeMode::Picker),
            Some(Action::HomeKey(SearchKey::Char('j'))),
        );
        assert_eq!(
            m.map_home(k('k'), HomeMode::Picker),
            Some(Action::HomeKey(SearchKey::Char('k'))),
        );
        // Arrows and Ctrl-N/P move.
        assert_eq!(
            m.map_home(code(KeyCode::Up), HomeMode::Picker),
            Some(Action::HomeMove(-1)),
        );
        assert_eq!(
            m.map_home(ctrl('n'), HomeMode::Picker),
            Some(Action::HomeMove(1)),
        );
        // Esc is the two-stage cancel: the path first, the overlay second.
        assert_eq!(
            m.map_home(code(KeyCode::Esc), HomeMode::Picker),
            Some(Action::HomeKey(SearchKey::Cancel)),
        );
    }

    #[test]
    fn tab_in_search_reads_the_results_as_a_document() {
        let mut m = Keys::new();
        assert_eq!(
            m.map_home(code(KeyCode::Tab), HomeMode::Search),
            Some(Action::HomeOpenResults),
        );
        assert_eq!(
            m.map_home(code(KeyCode::Tab), HomeMode::Filter),
            None,
            "the filter spends no key it does not need"
        );
        assert_eq!(m.map_home(code(KeyCode::Tab), HomeMode::Normal), None);
    }

    #[test]
    fn help_types_to_narrow_and_arrows_scroll() {
        assert_eq!(
            Keys::map_help(k('f')),
            Some(Action::HelpKey(SearchKey::Char('f'))),
        );
        assert_eq!(
            Keys::map_help(k('q')),
            Some(Action::HelpKey(SearchKey::Char('q'))),
            "q types now; F1 or Esc closes",
        );
        assert_eq!(
            Keys::map_help(k(' ')),
            Some(Action::HelpKey(SearchKey::Char(' '))),
            "multi-word filters need their space",
        );
        assert_eq!(
            Keys::map_help(code(KeyCode::Down)),
            Some(Action::Scroll(Span::Line, 1)),
        );
        assert_eq!(
            Keys::map_help(code(KeyCode::Up)),
            Some(Action::Scroll(Span::Line, -1)),
        );
        assert_eq!(
            Keys::map_help(ctrl('n')),
            Some(Action::Scroll(Span::Line, 1)),
            "the vim reflex survives, on Ctrl",
        );
        assert_eq!(
            Keys::map_help(code(KeyCode::Esc)),
            Some(Action::HelpKey(SearchKey::Cancel)),
        );
        assert_eq!(Keys::map_help(code(KeyCode::Enter)), None);
        assert_eq!(Keys::map_help(code(KeyCode::Tab)), None);
        assert_eq!(Keys::map_help(k('Q')), Some(Action::Quit));
        assert_eq!(Keys::map_help(k('T')), Some(Action::ThemeCycle));
        assert_eq!(
            Keys::map_help(code(KeyCode::F(1))),
            Some(Action::HelpToggle),
            "the function key still toggles from inside"
        );
    }

    #[test]
    fn help_filtering_is_fuzzy_and_drops_group_headers() {
        let rows = help_matching(HOME_HELP, "");
        assert_eq!(rows.len(), HOME_HELP.len(), "empty shows everything");
        let rows = help_matching(READER_HELP, "collapse");
        assert!(!rows.is_empty(), "something mentions collapsing");
        for &i in &rows {
            assert_ne!(READER_HELP[i].0, "§", "groups never match");
        }
        assert!(
            rows.iter().any(|&i| READER_HELP[i].0 == "za"),
            "the fold row is found: {:?}",
            rows.iter().map(|&i| READER_HELP[i].0).collect::<Vec<_>>(),
        );
        assert!(
            help_matching(READER_HELP, "zzz-no-such-key").is_empty(),
            "no match is an empty list, not the table"
        );
    }

    #[test]
    fn tab_and_sideways_arrows_browse_without_choosing() {
        let mut m = Keys::new();
        assert_eq!(
            m.map_home(code(KeyCode::Tab), HomeMode::Picker),
            Some(Action::PickerDescend),
        );
        assert_eq!(
            m.map_home(code(KeyCode::Right), HomeMode::Picker),
            Some(Action::PickerDescend),
        );
        assert_eq!(
            m.map_home(code(KeyCode::Left), HomeMode::Picker),
            Some(Action::PickerUp),
        );
        // Nowhere else: the file list has no folder to drill into.
        assert_eq!(m.map_home(code(KeyCode::Tab), HomeMode::Normal), None);
        assert_eq!(m.map_home(code(KeyCode::Left), HomeMode::Normal), None);
    }

    #[test]
    fn the_z_prefix_folds_za_zm_zr() {
        let mut m = Keys::new();
        assert_eq!(m.map(k('z'), false), None, "z waits");
        assert_eq!(m.map(k('a'), false), Some(Action::FoldToggle));
        m.map(k('z'), false);
        assert_eq!(m.map(k('M'), false), Some(Action::FoldAll));
        m.map(k('z'), false);
        assert_eq!(m.map(k('R'), false), Some(Action::UnfoldAll));
        assert_eq!(
            m.map(k('a'), false),
            Some(Action::NoteEdit),
            "a alone edits a note — the prefix was consumed"
        );
    }

    #[test]
    fn capital_b_toggles_the_breadcrumb_in_the_reader_only() {
        let mut m = Keys::new();
        assert_eq!(m.map(k('B'), false), Some(Action::BreadcrumbToggle));
        assert_eq!(
            m.map(k('B'), true),
            Some(Action::SearchKey(SearchKey::Char('B'))),
            "while typing a search, B is a letter"
        );
    }

    #[test]
    fn capital_h_toggles_hints_but_still_types_where_typing_goes_elsewhere() {
        let mut m = Keys::new();
        assert_eq!(m.map(k('H'), false), Some(Action::HintsToggle));
        assert_eq!(
            m.map(k('H'), true),
            Some(Action::SearchKey(SearchKey::Char('H'))),
            "while typing a search, H is a letter"
        );
        assert_eq!(
            m.map_home(k('H'), HomeMode::Normal),
            Some(Action::HintsToggle)
        );
        assert_eq!(
            m.map_home(k('H'), HomeMode::Filter),
            Some(Action::HomeKey(SearchKey::Char('H'))),
            "while filtering, H is a letter"
        );
    }

    /// A hint that would not act is a lie. Every footer hint key, pressed in
    /// the state that advertises it, must produce an action from the REAL
    /// dispatcher. `("type", …)` entries are prose and skipped.
    #[test]
    #[allow(clippy::too_many_lines)] // one table walk; the cases ARE the test
    fn every_footer_hint_key_acts_in_its_own_state() {
        // The keypress sequence exercising a hint; the LAST press must yield
        // Some(action). `zz` needs two presses — the first arms the prefix.
        fn probe(key: &str) -> Option<Vec<KeyEvent>> {
            Some(match key {
                // Prose, not keys: a sentence in the hint slot, and the
                // first-run invitation's two gestures.
                "type" | "click" | "right-click" => return None,
                "j/k" => vec![k('j')],
                "k" => vec![k('k')],
                "F" => vec![k('F')],
                "A" => vec![k('A')],
                "y" => vec![k('y')],
                "↑/↓" | "↓" => vec![code(KeyCode::Down)],
                "↑" => vec![code(KeyCode::Up)],
                "→" => vec![code(KeyCode::Right)],
                "spc" => vec![k(' ')],
                "/" => vec![k('/')],
                "o" => vec![k('o')],
                "h" => vec![k('h')],
                "d" => vec![k('d')],
                "e" => vec![k('e')],
                "i" => vec![k('i')],
                "n/N" => vec![k('n')],
                "zz" => vec![k('z'), k('z')],
                "tab" => vec![code(KeyCode::Tab)],
                "enter" => vec![code(KeyCode::Enter)],
                "esc" => vec![code(KeyCode::Esc)],
                other => panic!("unmapped footer hint key {other:?} — extend probe()"),
            })
        }
        type Dispatch = Box<dyn Fn(&[KeyEvent]) -> Option<Action>>;
        type Case = (&'static str, &'static [Hint], Dispatch);
        // Feed the whole sequence IN ORDER (a prefix key like the first `z`
        // must actually arm) and judge only the final press.
        let reader = |searching: bool| -> Dispatch {
            Box::new(move |evs| {
                let mut m = Keys::new();
                evs.iter().fold(None, |_, e| m.map(*e, searching))
            })
        };
        let home = |mode: HomeMode| -> Dispatch {
            Box::new(move |evs| {
                let mut m = Keys::new();
                evs.iter().fold(None, |_, e| m.map_home(*e, mode))
            })
        };
        let outline: Dispatch = Box::new(|evs| evs.iter().fold(None, |_, e| Keys::map_outline(*e)));
        let help: Dispatch = Box::new(|evs| evs.iter().fold(None, |_, e| Keys::map_help(*e)));
        let pane = |map: fn(KeyEvent) -> Option<Action>| -> Dispatch {
            Box::new(move |evs| evs.iter().fold(None, |_, e| map(*e)))
        };

        let cases: Vec<Case> = vec![
            ("reading", HINT_READING, reader(false)),
            ("first-run", HINT_FIRST_RUN, reader(false)),
            ("streaming", HINT_STREAMING, reader(false)),
            ("following", HINT_FOLLOWING, reader(false)),
            ("auto-reading", HINT_AUTO, reader(false)),
            ("search-typing", HINT_SEARCH_TYPING, reader(true)),
            ("matches", HINT_MATCHES, reader(false)),
            ("link", HINT_LINK, reader(false)),
            ("outline", HINT_OUTLINE, outline),
            ("help", HINT_HELP, help),
            ("settings", HINT_SETTINGS, pane(Keys::map_settings)),
            ("bookmarks", HINT_MARKS, pane(Keys::map_marks)),
            ("backlinks", HINT_BACKLINKS, pane(Keys::map_backlinks)),
            ("forward", HINT_FORWARD, pane(Keys::map_forward)),
            ("info", HINT_INFO, pane(Keys::map_info)),
            ("notes", HINT_NOTES, pane(|e| Keys::map_notes(e, false))),
            (
                "note-draft",
                HINT_NOTE_DRAFT,
                pane(|e| Keys::map_notes(e, true)),
            ),
            ("lightbox", HINT_LIGHTBOX, pane(Keys::map_lightbox)),
            ("menu", HINT_MENU, pane(Keys::map_menu)),
            ("home-browse", HINT_HOME_BROWSE, home(HomeMode::Normal)),
            ("home-filter", HINT_HOME_FILTER, home(HomeMode::Filter)),
            ("home-search", HINT_HOME_SEARCH, home(HomeMode::Search)),
            ("home-picker", HINT_HOME_PICKER, home(HomeMode::Picker)),
        ];
        let mut checked = 0;
        for (state, table, dispatch) in cases {
            for h in table {
                let Some(evs) = probe(h.key) else {
                    assert!(
                        h.click.is_none(),
                        "{state}: `{}` names no key, so it cannot be a button either",
                        h.key
                    );
                    continue;
                };
                let acted = dispatch(&evs);
                assert!(
                    acted.is_some(),
                    "footer lies: {state} hints `{} {}` but the key is inert",
                    h.key,
                    h.label
                );
                // The stronger half, and the reason the third column can be
                // trusted: the BUTTON must do what the KEY does. Without this
                // the two drift, and a footer that lies about what clicking
                // it will do is worse than one that offers no clicking at all.
                assert_eq!(
                    h.click, acted,
                    "{state}: clicking `{} {}` would do something its key does not",
                    h.key, h.label
                );
                // A pane border paints `↑/↓` as two buttons, the up one
                // through `upward` — which must be what `Up` does.
                if h.key == "↑/↓" {
                    let up = dispatch(&[code(KeyCode::Up)]);
                    assert!(up.is_some(), "{state}: `↑` is inert");
                    assert_eq!(
                        h.click.and_then(upward),
                        up,
                        "{state}: clicking `↑` would do something the key does not"
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 20, "the tables must be walked, got {checked}");
    }

    #[test]
    fn the_thumb_is_end_anchored_top_and_bottom() {
        // 20 rows over 100: viewport share = 4 rows of thumb, 16 of track.
        assert_eq!(thumb_geometry(20, 100, 0), (0, 4), "top at the top");
        assert_eq!(thumb_geometry(20, 100, 80), (16, 4), "BOTTOM at the bottom");
        assert_eq!(thumb_geometry(20, 100, 40), (8, 4), "middle in the middle");
        assert_eq!(thumb_geometry(20, 10, 0), (0, 20), "fits -> full-bar thumb");
    }

    #[test]
    fn dragging_is_the_exact_inverse_and_clamps() {
        // Round-trip at every track position: paint(drag(y)) == y.
        for y in 0..=16u16 {
            let row = drag_target(y, 0, 20, 100, 80);
            let (top, _) = thumb_geometry(20, 100, row);
            assert_eq!(top, y, "row {row} for pointer {y}");
        }
        assert_eq!(drag_target(200, 0, 20, 100, 80), 80, "past the end clamps");
        assert_eq!(drag_target(0, 5, 20, 100, 80), 0, "above the grab clamps");
        assert_eq!(drag_target(5, 0, 20, 10, 0), 0, "full-bar thumb: no track");
    }

    #[test]
    fn n_steps_matches_and_respects_a_count() {
        assert_eq!(seq(&[k('3'), k('n')]), vec![Action::MatchStep(3)]);
        assert_eq!(seq(&[k('N')]), vec![Action::MatchStep(-1)]);
    }

    /// **The keys a beginner presses that used to do nothing.**
    ///
    /// Each of these was unbound before, so none of them takes anything
    /// away from a vim user — that is the whole reason they were free to
    /// take. Break-checked: each assertion fails against the old keymap.
    #[test]
    fn the_beginner_reflex_keys_are_bound_and_cost_vim_nothing() {
        let mut m = Keys::new();
        // The back reflex, from every browser and file manager there is.
        assert_eq!(m.map(code(KeyCode::Backspace), false), Some(Action::Back));
        assert_eq!(m.map(code(KeyCode::Left), false), Some(Action::Back));
        // Right follows a link, the same as Enter.
        assert_eq!(m.map(code(KeyCode::Right), false), Some(Action::LinkFollow));
        // The zoom reflex, spelled every way a keyboard prints it.
        for c in ['+', '='] {
            assert_eq!(m.map(k(c), false), Some(Action::MeasureStep(1)), "{c}");
        }
        for c in ['-', '_'] {
            assert_eq!(m.map(k(c), false), Some(Action::MeasureStep(-1)), "{c}");
        }
        // PageUp/PageDown worked in the reader and were dead on the whole
        // home screen.
        assert_eq!(
            m.map_home(code(KeyCode::PageDown), HomeMode::Normal),
            Some(Action::HomePage(1)),
        );
        assert_eq!(
            m.map_home(code(KeyCode::PageUp), HomeMode::Normal),
            Some(Action::HomePage(-1)),
        );
        // Ctrl-G and Ctrl-Z used to arm the `g` / `z` prefixes and then
        // eat the next keystroke, with nothing on screen saying why.
        assert_eq!(m.map(ctrl('g'), false), None, "Ctrl-G arms nothing");
        assert_eq!(
            m.map(k('j'), false),
            Some(Action::Scroll(Span::Line, 1)),
            "so the key after it is not swallowed"
        );
        assert_eq!(m.map(ctrl('z'), false), None, "Ctrl-Z arms nothing");
        assert_eq!(
            m.map(k('j'), false),
            Some(Action::Scroll(Span::Line, 1)),
            "nor after that one"
        );
        // …but the bare vim prefixes still work.
        assert_eq!(m.map(k('z'), false), None, "z arms the prefix");
        assert_eq!(m.map(k('z'), false), Some(Action::Recenter(Where::Middle)));

        // F3 is "find next" almost everywhere, and was unbound.
        assert_eq!(
            m.map(code(KeyCode::F(3)), false),
            Some(Action::MatchStep(1))
        );

        // …and the vim set is untouched by all of it.
        assert_eq!(
            m.map(k('j'), false),
            Some(Action::Scroll(Span::Line, 1)),
            "j still scrolls"
        );
        assert_eq!(
            m.map(code(KeyCode::Enter), false),
            Some(Action::LinkFollow),
            "Enter still follows"
        );
    }

    /// Every list pane closes on `q`, the way it closes on Esc: the man page
    /// promises it of each, and the bookmark list alone ignored it.
    /// The help sheet answers the words a reader would type for the keys
    /// the tutorial teaches: `backspace`, `width` and `image` found nothing.
    #[test]
    fn the_help_filter_finds_back_width_and_images() {
        for word in ["backspace", "back", "width", "wider", "image", "+"] {
            assert!(
                !help_matching(READER_HELP, word).is_empty(),
                "nothing in help for {word:?}"
            );
        }
    }

    #[test]
    fn every_list_pane_closes_on_q() {
        let q = k('q');
        assert_eq!(Keys::map_marks(q), Some(Action::MarkListToggle));
        assert_eq!(Keys::map_backlinks(q), Some(Action::BacklinksToggle));
        assert_eq!(Keys::map_forward(q), Some(Action::ForwardToggle));
        assert_eq!(Keys::map_info(q), Some(Action::InfoToggle));
        assert_eq!(Keys::map_settings(q), Some(Action::SettingsToggle));
    }

    /// The help tables' third column is what a click on the row runs, and
    /// the state layer reads it without a dispatcher (`keymap::HelpRow`).
    /// Here it is held to the dispatcher: every row's column is exactly
    /// what pressing its keys produces, in the screen the table is for.
    #[test]
    fn every_help_row_runs_what_its_key_does() {
        let mut buttons = 0;
        for (table, home) in [(READER_HELP, false), (HOME_HELP, true)] {
            for &(key, desc, runs) in table {
                let pressed = if key == "§" {
                    None
                } else {
                    help_row_action(key, home)
                };
                assert_eq!(
                    runs,
                    pressed,
                    "{key:?} ({desc}) on the {} sheet",
                    if home { "home" } else { "reader" }
                );
                buttons += usize::from(runs.is_some());
            }
        }
        assert!(buttons > 40, "the column must be read, got {buttons}");
    }

    /// [`MENU_KEYS`] is what the menu builder asks instead of pressing a key
    /// through [`Keys::map_menu`]; it must name every printable key the menu
    /// takes, and nothing else.
    #[test]
    fn every_printable_key_the_menu_takes_is_listed() {
        let printable = (' '..='~').chain("éßж→↓".chars());
        for c in printable {
            let takes = Keys::map_menu(k(c)).is_some();
            assert_eq!(MENU_KEYS.contains(&c), takes, "{c:?}");
            assert_eq!(menu_takes(&c.to_string()), takes, "{c:?}");
        }
        assert!(!menu_takes("qq"), "a key name, not a key");
    }

    /// Every row of the sheet is either a button or a sentence, and which
    /// is which is written down. A new row that names a key the parser
    /// cannot read would otherwise be a row that looks like the others and
    /// does nothing when clicked.
    #[test]
    fn every_help_row_runs_its_key_or_is_known_to_be_a_sentence() {
        let inert = |table: &[HelpRow], home: bool| -> Vec<&'static str> {
            table
                .iter()
                .filter(|(key, _, _)| *key != "§")
                .filter(|(key, _, _)| help_row_action(key, home).is_none())
                .map(|(key, _, _)| *key)
                .collect()
        };
        assert_eq!(
            inert(READER_HELP, false),
            [
                "42G",    // an example of a count, not a key
                "Ctrl-W", // only while typing
                "click copy",
                "drag",
                "2× click",
                "wheel",
                "right-click",
                "menu button",
                "hover",
                "click a section",
                "click a name",
                "click a [^mark]",
                "in a footnote box",
                "click a tag",
                "click a row",
                "click beside",
                "how it works",
                "if nothing pastes",
            ]
        );
        assert_eq!(
            inert(HOME_HELP, true),
            [
                "click",
                "double-click",
                "Tab",    // search results: only while searching
                "Esc",    // only while typing
                "Ctrl-W", // only while typing
                "Tab →",  // the folder browser's
                "click a segment",
                "right-click",
            ]
        );
    }

    #[test]
    fn a_help_row_runs_exactly_what_its_key_runs() {
        let reader = |key: &str| help_row_action(key, false);
        assert_eq!(reader("o"), Some(Action::OutlineToggle));
        assert_eq!(reader("zM zR"), Some(Action::FoldAll), "a two-key sequence");
        assert_eq!(reader("gg G Home End"), Some(Action::GoToStart));
        assert_eq!(reader("Ctrl-O"), Some(Action::Back));
        assert_eq!(
            reader("Space PgDn PgUp b"),
            Some(Action::Scroll(Span::Page, 1))
        );
        assert_eq!(reader("Tab Shift-Tab"), Some(Action::LinkStep(1)));
        assert_eq!(reader("\""), Some(Action::MarkListToggle));
        // The file list: `←` is the folder browser's, so the row's second
        // key is the one that acts here.
        assert_eq!(help_row_action("← Backspace", true), Some(Action::HomeUp));
        assert_eq!(help_row_action("#", true), Some(Action::HomeTags));
        assert_eq!(help_row_action("1 2 3", true), Some(Action::HomeResume(0)));
    }

    #[test]
    fn every_help_row_fits_the_panel_without_truncating() {
        // The painter gives rows `2 + 18 + 1` cells of prefix inside the 50
        // inner cells of a 52-wide panel: keys get 18, descriptions 29. A
        // row that doesn't fit silently truncates on screen — this makes it
        // red instead. (It happened twice: "scroll; drag the bar to jump"
        // once lost its tail, and then this comment's own arithmetic was
        // off by one — the prefix was 22 — so every description written to
        // the limit of 29 lost its last letter while this test passed.
        // `tests/help_sheet.rs` checks the painted cells, which is the
        // check that cannot be wrong about what was painted.)
        for (key, desc, _) in READER_HELP.iter().chain(HOME_HELP) {
            if *key == "§" {
                continue;
            }
            assert!(
                carrel_core::display_width(key) <= 18,
                "key column overflows: {key:?}"
            );
            assert!(
                carrel_core::display_width(desc) <= 29,
                "description overflows the panel: {desc:?}"
            );
        }
    }

    #[test]
    fn o_toggles_the_outline_and_outline_mode_types_and_moves() {
        let mut m = Keys::new();
        assert_eq!(m.map(k('o'), false), Some(Action::OutlineToggle));
        assert_eq!(m.map(ctrl('o'), false), Some(Action::Back), "Ctrl-O intact");
        assert_eq!(
            Keys::map_outline(k('x')),
            Some(Action::OutlineKey(SearchKey::Char('x')))
        );
        assert_eq!(
            Keys::map_outline(code(KeyCode::Enter)),
            Some(Action::OutlineJump)
        );
        assert_eq!(
            Keys::map_outline(code(KeyCode::Esc)),
            Some(Action::OutlineKey(SearchKey::Cancel))
        );
        assert_eq!(
            Keys::map_outline(code(KeyCode::Down)),
            Some(Action::OutlineMove(1))
        );
        assert_eq!(Keys::map_outline(ctrl('p')), Some(Action::OutlineMove(-1)));
    }

    #[test]
    fn h_and_f1_open_help_in_the_reader_and_home_normal_mode() {
        let mut m = Keys::new();
        assert_eq!(m.map(k('h'), false), Some(Action::HelpToggle));
        assert_eq!(m.map(code(KeyCode::F(1)), false), Some(Action::HelpToggle));
        assert_eq!(
            m.map_home(k('h'), HomeMode::Normal),
            Some(Action::HelpToggle)
        );
        assert_eq!(
            m.map_home(code(KeyCode::F(1)), HomeMode::Filter),
            Some(Action::HelpToggle),
            "F1 works even while filtering"
        );
        assert_eq!(
            m.map_home(k('h'), HomeMode::Filter),
            Some(Action::HomeKey(SearchKey::Char('h'))),
            "h types into the filter"
        );
    }

    /// Every Action variant must either name a key or be listed as
    /// deliberately unbound. The exhaustive match now lives in [`accel`],
    /// which the menus read too — so this test guards the help tables AND
    /// every accelerator a menu prints, from one place.
    #[test]
    fn every_action_is_documented_or_deliberately_not() {
        use crate::action::Action as A;
        let doc_key = accel;
        let all_rows: String = READER_HELP
            .iter()
            .chain(HOME_HELP)
            .map(|(key, _, _)| *key)
            .collect::<Vec<_>>()
            .join(" | ");
        // One representative per documented variant must appear in a table.
        for a in [
            A::Scroll(Span::Line, 1),
            A::GoToStart,
            A::GoToEnd,
            A::GoToRow(0),
            A::BlockStep(1),
            A::Recenter(Where::Middle),
            A::SearchOpen(Direction::Forward),
            A::MatchStep(1),
            A::LinkStep(1),
            A::LinkFollow,
            A::Back,
            A::Dismiss,
            A::CloseFile,
            A::ThemeCycle,
            A::TableToggle,
            A::RenderedToggle,
            A::HelpToggle,
            A::OutlineToggle,
            A::Quit,
            A::HomeMove(1),
            A::HomeGo(Edge::First),
            A::HomeOpen,
            A::HomeFilterMode,
            A::HomeSearchMode,
            A::HomeTags,
            A::HomeSort,
            A::PickerOpen,
        ] {
            if let Some(key) = doc_key(a) {
                let first = key.split_whitespace().next().unwrap();
                assert!(
                    all_rows.contains(first),
                    "action {a:?} documents key {first:?} but no help row mentions it"
                );
            }
        }
    }
}
