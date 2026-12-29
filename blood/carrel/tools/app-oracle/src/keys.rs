use std::fmt::Write as _;

use carrel::action::{Action as A, Direction, Edge, NoteKey, SearchKey, Span, Where};
use carrel::home::HomeMode;
use carrel::keymap::{self, Hint, accel, help_matching, upward};
use carrel::keys::{Keys, drag_target, help_row_action, thumb_geometry};
use ratatui::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};

use crate::{Dice, quoted};

/// Actions by the order they first came in, 1 for the first, 0 for none.
/// What each number is, is written at the end, so that both sides may print
/// an action their own way.
struct Seen(Vec<A>);
impl Seen {
    fn id(&mut self, a: Option<A>) -> u64 {
        let Some(a) = a else { return 0 };
        if let Some(i) = self.0.iter().position(|b| *b == a) { return i as u64 + 1 }
        self.0.push(a);
        self.0.len() as u64
    }
}

fn presses() -> Vec<KeyEvent> {
    let mut codes: Vec<K> = (' '..='~').chain("éßж→".chars()).map(K::Char).collect();
    codes.extend([
        K::Enter, K::Esc, K::Tab, K::BackTab, K::Backspace, K::Insert, K::Delete, K::Left, K::Right, K::Up, K::Down,
        K::Home, K::End, K::PageUp, K::PageDown, K::F(1), K::F(2), K::F(3), K::F(12),
    ]);
    let mut v = vec![];
    for m in [0u8, 1, 2, 4, 3, 5, 6, 7, 8] {
        for &c in &codes { v.push(KeyEvent::new(c, KeyModifiers::from_bits(m).unwrap())) }
    }
    v
}

const STATEFUL: usize = 5;
fn press(k: &mut Keys, map: usize, p: KeyEvent) -> Option<A> {
    match map {
        0 => k.map(p, false),
        1 => k.map_home(p, HomeMode::Filter),
        2 => k.map_home(p, HomeMode::Normal),
        3 => k.map_home(p, HomeMode::Picker),
        4 => k.map_home(p, HomeMode::Search),
        5 => k.map(p, true),
        6 => Keys::map_notes(p, false),
        7 => Keys::map_notes(p, true),
        8 => Keys::map_lightbox(p),
        9 => Keys::map_help(p),
        10 => Keys::map_backlinks(p),
        11 => Keys::map_forward(p),
        12 => Keys::map_marks(p),
        13 => Keys::map_info(p),
        14 => Keys::map_settings(p),
        15 => Keys::map_outline(p),
        _ => Keys::map_menu(p),
    }
}

/// A line for each map and first key: a hash of what that key does and what
/// every key after it does. Then longer runs, the tables, and the scrollbar.
pub fn said() -> String {
    let mut o = String::new();
    let mut seen = Seen(vec![]);
    let all = presses();
    for map in 0..17 {
        for (i, &a) in all.iter().enumerate() {
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            let mut mix = |n: u64| h = (h ^ n).wrapping_mul(0x0100_0000_01b3);
            mix(seen.id(press(&mut Keys::new(), map, a)));
            if map < STATEFUL {
                for &b in &all {
                    let mut k = Keys::new();
                    press(&mut k, map, a);
                    mix(seen.id(press(&mut k, map, b)));
                }
            }
            writeln!(o, "map {map} key {i} {h:016x}").unwrap();
        }
    }
    for lead in ["10", "007", "99999999999999", "2147483648", "4g", "4z", "g1", "3\u{1b}", "12G", "5j", "5q", "gg", "zz"] {
        for &b in &all {
            let mut k = Keys::new();
            for c in lead.chars() {
                k.map(KeyEvent::new(if c == '\u{1b}' { K::Esc } else { K::Char(c) }, KeyModifiers::NONE), false);
            }
            let first = seen.id(k.map(b, false));
            write!(o, "{first} {} ", seen.id(k.map(all[usize::from(b'j' - b' ')], false))).unwrap();
            k.reset();
            write!(o, "{} ", seen.id(k.map(b, false))).unwrap();
        }
        o.push('\n');
    }
    for (table, home) in [(keymap::READER_HELP, false), (keymap::HOME_HELP, true)] {
        for (keys, what, runs) in table {
            quoted(&mut o, keys);
            quoted(&mut o, what);
            write!(o, " {} {}", seen.id(*runs), seen.id(help_row_action(keys, home))).unwrap();
            for word in keys.split_whitespace().chain(what.split_whitespace()) {
                write!(o, " {} {}", seen.id(help_row_action(word, false)), seen.id(help_row_action(word, true))).unwrap();
                // Each word, each start of it, and with a word after it.
                for (end, _) in word.char_indices().skip(1).chain([(word.len(), ' ')]) {
                    for filter in [word[..end].to_string(), format!(" {} {keys}", word[..end].to_uppercase())] {
                        write!(o, " {:?}", help_matching(table, &filter)).unwrap();
                    }
                }
            }
            o.push('\n');
        }
    }
    let hints: [&[Hint]; 25] = [keymap::HINT_READING, keymap::HINT_SEARCH_TYPING, keymap::HINT_STREAMING, keymap::HINT_FOLLOWING, keymap::HINT_AUTO, keymap::HINT_MATCHES, keymap::HINT_LINK, keymap::HINT_OUTLINE, keymap::HINT_SETTINGS, keymap::HINT_MARKS, keymap::HINT_BACKLINKS, keymap::HINT_FORWARD, keymap::HINT_INFO, keymap::HINT_NOTES, keymap::HINT_NOTE_DRAFT, keymap::HINT_PEEK, keymap::HINT_PEEK_FITS, keymap::HINT_LIGHTBOX, keymap::HINT_MENU, keymap::HINT_HELP, keymap::HINT_HOME_BROWSE, keymap::HINT_HOME_FILTER, keymap::HINT_HOME_SEARCH, keymap::HINT_FIRST_RUN, keymap::HINT_HOME_PICKER];
    for table in hints {
        for h in table {
            quoted(&mut o, h.key);
            quoted(&mut o, h.label);
            write!(o, " {} {} ", seen.id(h.click), seen.id(h.click.and_then(upward))).unwrap();
        }
        o.push('\n');
    }
    let every = vec![
            A::Scroll(Span::Page, -2),
            A::GoToStart,
            A::GoToEnd,
            A::BlockStep(-2),
            A::Recenter(Where::Bottom),
            A::AutoToggle,
            A::FollowToggle,
            A::FocusToggle,
            A::InfoToggle,
            A::TableToggle,
            A::TableScroll {
                block: None,
                delta: -1,
            },
            A::RenderedToggle,
            A::HelpToggle,
            A::SettingsToggle,
            A::SearchOpen(Direction::Backward),
            A::SearchKey(SearchKey::Char('x')),
            A::MatchStep(-2),
            A::FoldToggle,
            A::FoldAll,
            A::UnfoldAll,
            A::FoldAt(7),
            A::OutlineToggle,
            A::OutlineMove(-2),
            A::OutlineKey(SearchKey::Char('x')),
            A::OutlineJump,
            A::OutlineJumpAt(7),
            A::OutlineJumpTo(carrel_core::BlockIdx(4)),
            A::CrumbJump(carrel_core::NodeId(5)),
            A::LinkStep(-2),
            A::LinkFollow,
            A::LinkOpen(7),
            A::LinkCopy,
            A::Back,
            A::Forward,
            A::BackTo(7),
            A::BacklinksToggle,
            A::BacklinksMove(-2),
            A::BacklinksOpen,
            A::BacklinksOpenAt(7),
            A::ForwardToggle,
            A::ForwardMove(-2),
            A::ForwardOpen,
            A::ForwardOpenAt(7),
            A::FootnoteJump,
            A::FootnoteJumpAt(7),
            A::SiblingOpen,
            A::ImageOpen(Some(carrel_core::BlockIdx(4))),
            A::ImageStep(-2),
            A::SelectAnchor((3, 9)),
            A::SelectDrag((3, 9)),
            A::SelectRelease,
            A::SelectWord(7),
            A::SelectBlock(7),
            A::YankBlock,
            A::YankBlockAt(carrel_core::BlockIdx(4)),
            A::CodeStep(-2),
            A::CopyRef(7),
            A::CopySection(7),
            A::CopyQuote,
            A::TaskStep(-2),
            A::TaskOpen,
            A::ChangeStep(-2),
            A::MarkToggle,
            A::MarkNext,
            A::MarkListToggle,
            A::MarkListMove(-2),
            A::MarkListJump,
            A::MarkListJumpAt(7),
            A::HighlightAdd,
            A::HighlightAt(7),
            A::NoteAt(7),
            A::NoteEdit,
            A::NotesToggle,
            A::NoteMove(-2),
            A::NoteSelect(7),
            A::NoteJump,
            A::NoteNext,
            A::NoteDelete,
            A::NotesExport,
            A::NotesCopy,
            A::NoteInput(NoteKey::Save),
            A::Dismiss,
            A::CloseFile,
            A::GoHome,
            A::Quit,
            A::HomeMove(-2),
            A::HomePage(-2),
            A::HomeSelect(3),
            A::HomeGo(Edge::Last),
            A::HomeOpen,
            A::HomeKey(SearchKey::Char('x')),
            A::HomeNormalMode,
            A::HomeFilterMode,
            A::HomeSearchMode,
            A::HomeOpenResults,
            A::HomeTags,
            A::HomeOpenTags,
            A::TagOpen(7),
            A::HomeSort,
            A::HomeUp,
            A::HomeCrumb(3),
            A::HomeResume(3),
            A::WelcomeOpen,
            A::PickerOpen,
            A::PickerSelect(3),
            A::PickerChoose,
            A::PickerCancel,
            A::PickerDescend,
            A::PickerUp,
            A::ImageAllow(carrel_core::BlockIdx(4), 7),
        A::GoToRow(3), A::ThemeCycle, A::HintsToggle, A::BreadcrumbToggle, A::FootnotePeek { at: (1, 2), byte: 3 },
        A::PeekGo, A::PeekScroll(2), A::AutoTick, A::DragScroll((1, 2)), A::HelpKey(SearchKey::Clear), A::HelpRun(1),
        A::ScrollTo(1), A::Hover((1, 2)), A::MenuOpen { at: (1, 2), byte: None }, A::MenuMove(1), A::MenuHover(1),
        A::MenuChoose, A::MenuPick(1), A::MenuClose, A::Absorb, A::PaneClose, A::MeasureStep(1), A::SettingsMove(1),
        A::SettingsAdjust(1), A::SettingsPickAt(1), A::TableScroll { block: None, delta: 1 },
    ];
    for a in every {
        write!(o, "{} {} {} ", seen.id(Some(a)), seen.id(upward(a)), a.is_backdrop()).unwrap();
        quoted(&mut o, accel(a).unwrap_or("-"));
        quoted(&mut o, accel(a).map_or("-", keymap::first));
        writeln!(o, " {}", accel(a).is_some_and(|k| keymap::menu_takes(keymap::first(k)))).unwrap();
    }
    let mut dice = Dice(20_260_101);
    for i in 0..200_000u32 {
        let wide = if i % 2 == 0 { 300 } else { 4_000_000_000 };
        let (h, total) = (dice.roll(120) as u16, dice.roll(wide) as u32);
        let t = thumb_geometry(h, total, dice.roll(u64::from(total) + 9) as u32);
        let d = drag_target(dice.roll(130) as u16, dice.roll(9) as u16, h, total, total.saturating_sub(u32::from(h)));
        write!(o, "{} {} {d}{}", t.0, t.1, if i % 10 == 9 { '\n' } else { ' ' }).unwrap();
    }
    for a in &seen.0 { writeln!(o, "= {a:?}").unwrap() }
    o
}
