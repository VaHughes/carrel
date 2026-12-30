//! Plays a script to the Rust `App` and says all that shows after each step.
//! `blood/carrel/src/oracle_app_tests.blood` does the same and explains it.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use carrel::action::{Action as A, Direction, SearchKey};
use carrel::app::{self, App, Outcome, Pane, Screen};
use carrel::keys::Keys;
use carrel_core::{BlockIdx, Document, LinkId, NodeId};
use carrel_state::scan::Entry;
use ratatui::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};

use crate::frame::{Look, paint};
use crate::quoted;

/// Cut out of main.rs by build.sh, for it is private there.
mod dispatch {
    use carrel::app::{App, Pane};
    use carrel::home;
    use carrel::keys::Keys;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    include!("key_action.rs");
}

struct Script<'a> { s: &'a str, at: usize }
impl<'a> Script<'a> {
    fn line(&mut self) -> Option<&'a str> {
        if self.at >= self.s.len() { return None }
        let rest = &self.s[self.at..];
        let n = rest.find('\n').unwrap_or(rest.len());
        self.at += n + 1;
        Some(&rest[..n])
    }
    fn body(&mut self, n: usize) -> &'a str {
        let b = &self.s[self.at..self.at + n];
        self.at += n + 1;
        b
    }
}

fn numbers(l: &str) -> Vec<i64> { l.split(' ').skip(1).map(|w| w.parse().unwrap_or(0)).collect() }

pub struct World { pub app: App, keys: Keys, files: Vec<PathBuf>, bodies: Vec<String>, docs: PathBuf, home_before: bool, out: Vec<String>, look: Look, now: u64, steps: u64 }

fn time(now: u64, n: u64) -> SystemTime { SystemTime::UNIX_EPOCH + Duration::from_secs(now - 9500 + n * 1000) }

fn entries(files: &[PathBuf], now: u64) -> Vec<Entry> {
    files.iter().enumerate().map(|(i, p)| Entry { path: p.clone(), mtime: time(now, i as u64) }).collect()
}

pub fn said(script: &str) -> String {
    let root = PathBuf::from(std::env::var("CASE").unwrap());
    let _ = std::fs::remove_dir_all(&root);
    let docs = root.join("docs");
    for d in ["docs/sub", "home/notes", "config/carrel", "state/carrel", "cache/carrel"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::env::set_current_dir(&docs).unwrap();
    // SAFETY: there is one thread.
    unsafe {
        std::env::set_var("HOME", root.join("home"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_STATE_HOME", root.join("state"));
        std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
    }
    let mut s = Script { s: script, at: 0 };
    let (mut size, mut open, mut files, mut bodies, mut steps) = (vec![80, 24], "", vec![], vec![], vec![]);
    let mut opts = vec![1, 1, 0, 1, 90, 0, 0];
    let mut look = Look::default();
    while let Some(l) = s.line() {
        let w: Vec<&str> = l.split(' ').collect();
        match w[0] {
            "size" => size = numbers(l),
            "opts" => opts = numbers(l),
            "open" => open = &l[5..],
            "file" => {
                let p = docs.join(w[2..].join(" "));
                std::fs::write(&p, s.body(w[1].parse().unwrap())).unwrap();
                files.push(p);
            }
            "pic" => std::fs::write(docs.join(w[1]), "").unwrap(),
            "look" => {
                let n = numbers(l);
                look.on = true;
                paint(n[0], n[1] == 1);
                look.kitty = n[2] == 1;
            }
            "body" => bodies.push(s.body(w[1].parse().unwrap()).to_string()),
            "" => {}
            _ => steps.push(l),
        }
    }
    let (cols, rows) = (size[0] as u16, size[1] as u16);
    let mut w = World::start(&root, docs, files, bodies, open, cols, rows, &opts);
    w.look = look;
    let mut o = String::new();
    w.say(&mut o);
    for l in steps {
        writeln!(o, "== {l}").unwrap();
        let out = w.step(l);
        writeln!(o, "{out:?}").unwrap();
        if w.app.theme_cycle && w.look.on { w.app.theme_name = carrel::theme::cycle_theme().into() }
        w.say(&mut o);
        w.app.clipboard = None;
        w.app.theme_cycle = false;
        w.app.goto_home = None;
        if out == Outcome::Quit { break }
    }
    o.push_str("== files\n");
    for d in ["config/carrel", "state/carrel"] { tree(&mut o, &root.join(d)) }
    o.replace(root.to_str().unwrap(), "/R")
}

fn tree(o: &mut String, d: &Path) {
    if !d.is_dir() { return }
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() { tree(o, &p); continue }
        let name = p.file_name().unwrap().to_str().unwrap();
        if name.contains("lock") { continue }
        writeln!(o, "{}:", p.display()).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        let mut lines: Vec<&str> = text.lines().collect();
        if name == "positions" { lines.sort_by_key(|l| l.rsplit('\t').next().unwrap().to_string()) }
        for l in lines {
            // The second it was saved in is not the same for both.
            let l: Vec<String> = l.split('\t').map(|w| if w.len() == 10 && w.starts_with("17") && w.parse::<u64>().is_ok() { "NOW".into() } else { w.to_string() }).collect();
            quoted(o, &l.join("\t"));
            o.push('\n');
        }
    }
}

fn key(l: &str) -> KeyEvent {
    let w: Vec<&str> = l.split(' ').collect();
    let code = match w[2] {
        "enter" => K::Enter, "esc" => K::Esc, "tab" => K::Tab, "backtab" => K::BackTab, "backspace" => K::Backspace,
        "delete" => K::Delete, "left" => K::Left, "right" => K::Right, "up" => K::Up, "down" => K::Down, "home" => K::Home,
        "end" => K::End, "pgup" => K::PageUp, "pgdn" => K::PageDown, "f1" => K::F(1),
        c => K::Char(char::from_u32(c.parse().unwrap()).unwrap()),
    };
    KeyEvent::new(code, KeyModifiers::from_bits(w[1].parse().unwrap()).unwrap())
}

/// `n` wrapped into the text, on a character boundary.
fn byte(doc: &Document, n: i64) -> u32 {
    let mut b = n as usize % (doc.text.len() + 1);
    while !doc.text.is_char_boundary(b) { b -= 1 }
    b as u32
}

impl World {
    #[allow(clippy::too_many_arguments)]
    fn start(root: &Path, docs: PathBuf, files: Vec<PathBuf>, bodies: Vec<String>, open: &str, cols: u16, rows: u16, opts: &[i64]) -> Self {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        let mut app = match open {
            "home" => App::new_home(docs.clone(), entries(&files, now), cols, rows),
            "pipe" => {
                let mut a = App::new("(stdin — streaming…)".into(), Document::parse(""), cols, rows);
                a.streaming = true;
                a.diff_ok = true;
                a.piped = Some(String::new());
                a
            }
            f => App::new(f.into(), Document::parse(""), cols, rows),
        };
        app.config_dir = Some(root.join("config/carrel"));
        app.launch_dir = Some(docs.clone());
        app.hints = opts[0] == 1;
        app.breadcrumb = opts[1] == 1;
        app.outline_margin = opts[2] == 1;
        app.hyphenate = opts[3] == 1;
        app.max_width = opts[4] as u16;
        app.theme_name = "terminal";
        app.image_kind = Some("half blocks");
        app.first_run = opts[6] == 1;
        match open {
            "home" => {
                app.state_dir = Some(root.join("state/carrel"));
                app.titles = opts[5] == 1;
                let t = app.titles;
                app.home_mut().unwrap().show_titles = t;
                app.on_resize(cols, rows);
            }
            "pipe" => {
                app.library_root = Some(docs.clone());
                app.on_resize(cols, rows);
            }
            f => {
                app.state_dir = Some(root.join("state/carrel"));
                let p = docs.join(f);
                let src = app::read_document_counting(&p).map_or_else(|e| e.to_string(), |r| r.0);
                app.file = Some(p);
                app.show_document(app::adapt(&src, false));
                carrel::annotation_state::load(&mut app);
                app.library_root = Some(docs.clone());
                app.index_links();
                app.restore_position();
            }
        }
        let home_before = app.is_home();
        Self { app, keys: Keys::new(), files, bodies, docs, home_before, out: vec![], look: Look::default(), now, steps: 0 }
    }

    fn do_(&mut self, a: A) -> Outcome { app::update(&mut self.app, a) }

    fn step(&mut self, l: &str) -> Outcome {
        let out = self.act(l);
        // What the loop does when the list comes back.
        if self.app.is_home() && !self.home_before {
            // They are in the order of the second they were saved in, which is
            // not the same twice: by name instead.
            let mut recent = carrel::state::recent_in(self.app.state_dir.as_ref().unwrap());
            recent.sort_by(|a, b| a.path.cmp(&b.path));
            let rows: Vec<_> = recent.into_iter()
                .filter_map(|e| {
                    let p = PathBuf::from(&e.path);
                    p.is_file().then(|| carrel::home::resume_from(p, e.permille, e.words)).flatten()
                })
                .take(carrel::home::RESUME_ROWS).collect();
            self.app.home_mut().unwrap().resume = rows;
        }
        self.home_before = self.app.is_home();
        self.steps += 1;
        let cols = self.app.cols;
        if self.steps % 2 == 0 && self.look.on {
            if let Some(h) = self.app.home_mut() {
                if let (Some((path, mtime)), Some((_, _, pw))) = (h.preview_wanted(cols), carrel::home::preview_split(cols, h.show_preview)) {
                    let text = carrel::scan::head_of(&path);
                    let width = pw.saturating_sub(2);
                    let lines = text.as_deref().map(|t| carrel::home::preview_lines(t, width)).unwrap_or_default();
                    h.preview = Some(carrel::home::Preview { path, mtime, text, lines, width });
                }
            }
        }
        out
    }

    fn act(&mut self, l: &str) -> Outcome {
        let n = numbers(l);
        let g = |i: usize| n.get(i).copied().unwrap_or(0);
        let at = |i: usize| (g(i) as u16, g(i + 1) as u16);
        let w = l.split(' ').next().unwrap();
        let b = byte(&self.app.doc, g(0));
        let blocks = self.app.doc.block_count() as i64;
        let block = |k: i64| BlockIdx((k % (blocks + 1)) as u32);
        let u = g(0) as u32;
        let i = g(0) as i32;
        let a = match w {
            "k" => {
                let Some(a) = dispatch::key_action(&mut self.keys, &self.app, key(l)) else { return Outcome::Idle };
                a
            }
            "paint" => {
                paint(g(0), g(1) == 1);
                return Outcome::Redraw;
            }
            "f" => {
                self.look.size = Some(at(0));
                return Outcome::Redraw;
            }
            "z" => {
                self.app.on_resize(g(0) as u16, g(1) as u16);
                return Outcome::Redraw;
            }
            "w" => {
                let p = self.files[g(0) as usize % self.files.len()].clone();
                std::fs::write(&p, &self.bodies[g(1) as usize % self.bodies.len()]).unwrap();
                return Outcome::Idle;
            }
            // A folder that nothing can be saved in: it is a file.
            "broke" => {
                let d = self.docs.join(["../config/carrel", "../state/carrel"][g(0) as usize % 2]);
                let _ = std::fs::remove_dir_all(&d);
                let _ = std::fs::write(&d, "no folder");
                return Outcome::Idle;
            }
            "gone" => {
                let _ = std::fs::remove_file(&self.files[g(0) as usize % self.files.len()]);
                return Outcome::Idle;
            }
            "A" => {
                let Some(h) = self.app.home_mut() else { return Outcome::Idle };
                h.abort_scan();
                return Outcome::Redraw;
            }
            "r" => {
                match self.app.reload() {
                    Ok(()) => {}
                    Err(e) => self.app.note = Some(format!("reload failed: {e}")),
                }
                return Outcome::Redraw;
            }
            "p" => {
                let t = self.bodies[g(0) as usize % self.bodies.len()].clone();
                return app::paste_input(&mut self.app, &t);
            }
            "P" => {
                if !self.app.streaming { return Outcome::Idle }
                let mut t = self.app.piped.take().unwrap_or_default();
                t.push_str(&self.bodies[g(0) as usize % self.bodies.len()]);
                self.app.piped = Some(t.clone());
                if self.app.showing_pipe() { self.app.reload_from(&t) }
                return Outcome::Redraw;
            }
            "E" => {
                if !self.app.streaming { return Outcome::Idle }
                self.app.streaming = false;
                if g(0) > 0 {
                    self.app.pipe_stop = Some(if g(0) == 1 { carrel::stream::Stop::Bytes(64 << 20) } else { carrel::stream::Stop::Lines(1000) });
                    self.app.pipe_stop_unseen = true;
                }
                if self.app.showing_pipe() {
                    self.app.following = false;
                    self.app.path = self.app.pipe_label();
                    self.app.announce_pipe_stop();
                }
                return Outcome::Redraw;
            }
            "I" => {
                if self.app.is_home() { return Outcome::Idle }
                let v = if g(0) == 0 { carrel::images::plan(&mut self.app) } else { carrel::images::plan_consented(&mut self.app) };
                if g(0) == 0 { self.look.pictures.clear() }
                for (k, (b, p)) in v.into_iter().enumerate() {
                    self.out.push(format!("load {} {}", b.0, p.display()));
                    if k % 3 == 2 { self.app.image_errors.insert(b, "bad".into()); } else if !self.look.on || k % 5 != 3 {
                        if self.look.on { self.look.put(b, 300 + 90 * k as u32, 200, k as u32) }
                         self.app.image_dims.insert(b, (300 + 90 * k as u32, 200)); }
                }
                self.app.relayout();
                return Outcome::Redraw;
            }
            "D" => {
                if self.app.is_home() { return Outcome::Idle }
                let plan = carrel::diagrams::plan(&self.app.doc);
                for (b, r) in plan.refused { self.app.diagram_refused.insert(b, r); }
                for (b, src) in plan.requests {
                    self.out.push(format!("draw {} {}", b.0, src.len()));
                    self.app.diagram_art.insert(b, vec!["+----+".into(); 1 + src.len() % 9]);
                }
                self.app.relayout();
                return Outcome::Redraw;
            }
            "refuse" => {
                let plan = carrel::diagrams::plan(&self.app.doc);
                if self.app.is_home() || plan.requests.is_empty() { return Outcome::Idle }
                let one = plan.requests[g(0) as usize % plan.requests.len()].0;
                self.app.diagram_refused.insert(one, if g(1) == 0 { carrel::diagrams::Refused::TooLarge } else { carrel::diagrams::Refused::Budget });
                return Outcome::Redraw;
            }
            "T" => {
                if self.app.tags != carrel::tags::Request::Wanted { return Outcome::Idle }
                let mut index = carrel::tags::Index::default();
                for e in entries(&self.files, self.now) {
                    index.read += 1;
                    let tags = carrel_state::tags::tags_of(&e.path);
                    if !tags.is_empty() { index.tagged.push(carrel::tags::Tagged { path: e.path, mtime: e.mtime, tags, title: None }) }
                }
                self.app.tags = carrel::tags::Request::Ready(index);
                A::HomeOpenTags
            }
            "B" => {
                let rows = self.files.iter().map(|p| carrel::links::Backlink { path: p.clone(), line: "a line".into() }).collect();
                let Some(b) = self.app.backlinks.as_mut() else { return Outcome::Idle };
                b.rows = rows;
                b.done = true;
                return Outcome::Redraw;
            }
            "G" => {
                let hits = self.files.iter().enumerate().map(|(k, p)| carrel::grep::Hit {
                    path: p.clone(), count: k + 1, first_line: format!("hit {k}"),
                    matches: vec![carrel::grep::HitLine { lineno: k as u32 + 1, line: format!("hit {k}") }],
                }).collect();
                let Some(h) = self.app.home_mut() else { return Outcome::Idle };
                if h.mode != carrel::home::HomeMode::Search || h.query.trim().is_empty() { return Outcome::Idle }
                h.hits = hits;
                h.grep_done = true;
                return Outcome::Redraw;
            }
            "S" => {
                let v = entries(&self.files, self.now);
                let Some(h) = self.app.home_mut() else { return Outcome::Idle };
                if h.scanning || g(0) == 0 {
                    h.begin_rescan();
                    h.scanning = false;
                    let k = g(1) as usize % (v.len() + 1);
                    h.push_many(v[k..].to_vec());
                    h.finish_scan(g(2) as usize);
                } else {
                    h.push_many(v);
                }
                return Outcome::Redraw;
            }
            // A click, as the pointer makes one: a press, and a release.
            "g" => {
                let Some(p) = self.app.doc_press_at(at(0).0, at(0).1) else { return Outcome::Idle };
                self.do_(A::SelectAnchor(p));
                A::SelectRelease
            }
            "d" => {
                let Some(p) = self.app.doc_press_at(at(0).0, at(0).1) else { return Outcome::Idle };
                self.do_(A::SelectAnchor(p));
                if let Some(q) = self.app.doc_drag_at(at(2).0, at(2).1) { self.do_(A::SelectDrag(q)); }
                if g(4) == 1 { return Outcome::Redraw }
                A::SelectRelease
            }
            "word" | "blockat" => {
                let Some((s, _)) = self.app.doc_span_at(at(0).0, at(0).1) else { return Outcome::Idle };
                if w == "word" { A::SelectWord(s) } else { A::SelectBlock(s) }
            }
            "menuat" => {
                if self.app.blocked_pane().is_some() || self.app.pane().is_some() { return Outcome::Idle }
                A::MenuOpen { at: at(0), byte: self.app.doc_span_at(at(0).0, at(0).1).map(|(s, _)| s).filter(|_| !self.app.is_home()) }
            }
            "footat" => A::FootnotePeek { at: at(0), byte: self.app.footnote_marks.first().map_or(b, |r| r.0) + g(2) as u32 },
            "dragscroll" => A::DragScroll(at(0)),
            "hover" => A::Hover(at(0)),
            "menu" => A::MenuOpen { at: at(1), byte: Some(b) },
            "menuall" => A::MenuOpen { at: at(0), byte: None },
            "anchor" => { let e = byte(&self.app.doc, g(1)); A::SelectAnchor((b.min(e), b.max(e))) }
            "drag" => { let e = byte(&self.app.doc, g(1)); A::SelectDrag((b.min(e), b.max(e))) }
            "release" => A::SelectRelease,
            "select" => A::SelectBlock(b),
            "foldat" => A::FoldAt(b),
            "linkopen" => A::LinkOpen(u),
            "footjump" => A::FootnoteJumpAt(b),
            "yankat" => A::YankBlockAt(block(g(0))),
            "copyref" => A::CopyRef(b),
            "copysec" => A::CopySection(b),
            "hlat" => A::HighlightAt(b),
            "noteat" => A::NoteAt(b),
            "crumbjump" => A::CrumbJump(NodeId(u)),
            "outlineto" => A::OutlineJumpTo(block(g(0))),
            "outlineat" => A::OutlineJumpAt(u),
            "backto" => A::BackTo(u),
            "menupick" => A::MenuPick(u),
            "menuhover" => A::MenuHover(u),
            "paneclose" => A::PaneClose,
            "measure" => A::MeasureStep(i),
            "setpick" => A::SettingsPickAt(u),
            "helprun" => A::HelpRun(u),
            "scrollto" => A::ScrollTo(u),
            "gotorow" => A::GoToRow(u),
            "imgopen" => A::ImageOpen(Some(block(g(0)))),
            "imgallow" => A::ImageAllow(block(g(0)), self.app.image_plan),
            "tagopen" => {
                let mut at: Vec<u32> = self.app.card_tags.iter().map(|t| t.0.start).collect();
                at.extend(self.app.doc.text.match_indices('#').map(|(i, _)| i as u32 + 1));
                A::TagOpen(if at.is_empty() { b } else { at[b as usize % at.len()] })
            },
            "tick" => A::AutoTick,
            "homeselect" => A::HomeSelect(u as usize),
            "homecrumb" => A::HomeCrumb(u as usize),
            "homeresume" => A::HomeResume(u as usize),
            "picksel" => A::PickerSelect(u as usize),
            "backlinkat" => A::BacklinksOpenAt(u),
            "forwardat" => A::ForwardOpenAt(u),
            "markat" => A::MarkListJumpAt(u),
            "notesel" => A::NoteSelect(u),
            "sibling" => {
                self.app.sibling = Some(app::Sibling { path: self.files[g(0) as usize % self.files.len()].clone(), more: g(1) as u32 });
                return Outcome::Redraw;
            }
            "siblingopen" => A::SiblingOpen,
            "table" => A::TableScroll { block: (g(0) > 0).then(|| block(g(0))), delta: g(1) as i32 },
            "searchopen" => A::SearchOpen(if g(0) == 0 { Direction::Forward } else { Direction::Backward }),
            "accept" => A::SearchKey(SearchKey::Accept),
            "peekscroll" => A::PeekScroll(i),
            "goto" => {
                let p = self.files[g(0) as usize % self.files.len()].clone();
                if let Err(e) = self.app.open_path(&p) { self.app.set_note(format!("cannot open: {e}")) }
                return Outcome::Redraw;
            }
            w => panic!("no step {w}"),
        };
        self.do_(a)
    }

    fn say(&mut self, o: &mut String) {
        for l in self.out.drain(..) { writeln!(o, "{l}").unwrap() }
        let a = &self.app;
        writeln!(o, "at {} {} rows {} size {}x{} text {} {} {} x{} y{} gutter {}", a.view.anchor, a.view.scroll_row, a.layout.total_rows(),
            a.cols, a.rows, a.text_w(), a.bleed_w(), a.text_h(), a.text_x_now(), a.text_y(), a.gutter_w()).unwrap();
        writeln!(o, "path {} file {:?} home {} words {} left {:?} pm {}", a.path, a.file.as_deref().map(Shown), a.is_home(), a.words, a.minutes_left(), a.permille()).unwrap();
        text(o, "note", a.note.as_deref());
        writeln!(o, "sel {:?} {:?} {:?} link {:?} code {:?}", a.selection.as_ref().map(|r| (r.start, r.end)), a.sel_anchor, a.click_fold, a.selected_link.map(|l| l.0), a.code_focus.map(|b| b.0)).unwrap();
        writeln!(o, "marks {:?} changed {:?} opts {}", a.marks, a.changed.iter().map(|b| b.0).collect::<Vec<_>>(),
            [a.following, a.auto_read, a.focus, a.info, a.show_rendered, a.wrap_tables, a.hints, a.breadcrumb, a.outline_margin, a.hyphenate, a.titles, a.preview, a.setting_unsaved, a.first_run, a.streaming, a.theme_cycle, a.diff_ok, a.pipe_stop_unseen]
                .iter().map(|b| if *b { '1' } else { '0' }).collect::<String>()).unwrap();
        writeln!(o, "width {} info {} {:?} goto {:?} tags {} {:?}", a.max_width, a.info_scroll, a.info_links.as_ref().map(|c| (c.local, c.external, c.unresolved)),
            a.goto_home.as_deref().map(Shown), match a.tags { carrel::tags::Request::Idle => 0, carrel::tags::Request::Wanted => 1, _ => 2 }, a.tags_focus.as_deref().map(|t| Shown(Path::new(t)))).unwrap();
        text(o, "clip", a.clipboard.as_deref());
        if let Some(m) = &a.matches {
            writeln!(o, "matches {} {:?} {}", m.ranges.len(), m.current, m.ranges.iter().take(9).map(|r| format!("{}-{} ", r.start, r.end)).collect::<String>()).unwrap();
        }
        let mut v: Vec<u32> = a.folded.iter().map(|n| n.0).collect();
        v.sort();
        writeln!(o, "folds {v:?} {:?}", a.folded_details.iter().collect::<Vec<_>>()).unwrap();
        let mut v: Vec<u32> = a.dead_links.iter().map(|n| n.0).collect();
        v.sort();
        let mut f: Vec<(u32, String)> = a.link_files.iter().chain(&a.wiki).map(|(n, p)| (n.0, p.display().to_string())).collect();
        f.sort();
        writeln!(o, "dead {v:?} files {}", f.iter().map(|(n, p)| format!("{n}={p} ")).collect::<String>()).unwrap();
        for (name, stops) in [("back", &a.history), ("on", &a.future)] {
            for (p, place) in stops { writeln!(o, "{name} {} {}", p.display(), place.resolve(&a.doc).0).unwrap() }
        }
        writeln!(o, "desks {} {:?} root {:?} refer {:?}", a.desks.len(), a.on_desk, a.results_root.as_deref().map(Shown), a.reference_path()).unwrap();
        let mut t: Vec<(u32, u32)> = a.table_offsets.iter().map(|(b, n)| (b.0, *n)).collect();
        t.sort();
        let mut e: Vec<(u32, String)> = a.image_errors.iter().map(|(b, s)| (b.0, s.clone())).collect();
        e.sort();
        let mut m: Vec<(u32, usize)> = a.math_art.iter().map(|(b, m)| (b.0, m.display.rows.len())).collect();
        m.sort();
        writeln!(o, "tables {t:?} images {} {} {} errors {} math {m:?} art {} {}", a.image_dims.len(), a.image_outside.len(), a.image_plan,
            e.iter().map(|(b, s)| format!("{b}={s} ")).collect::<String>(), a.diagram_art.len(), a.diagram_refused.len()).unwrap();
        if let Some(s) = &a.sibling { writeln!(o, "sibling {} {}", s.path.display(), s.more).unwrap() }
        self.panes(o);
        let a = &self.app;
        let f = carrel::footer::of(a);
        write!(o, "foot {} {}", f.bulb, f.word).unwrap();
        for h in f.hints { write!(o, " [{}|{}]", h.key, h.label).unwrap() }
        o.push('\n');
        if !a.is_home() {
        let r = carrel::status::row(a, a.note.as_deref().unwrap_or(&a.path), a.cols);
        write!(o, "status {} ", r.icons).unwrap();
        for c in &r.trail { write!(o, "<{}|{}>", c.text, c.action.is_some()).unwrap() }
        write!(o, " {} ", r.left).unwrap();
        for c in &r.right { write!(o, "<{}|{}>", c.text, c.action.is_some()).unwrap() }
        o.push('\n');
        }
        if let Some(c) = carrel::breadcrumb::of(a, a.cols) {
            writeln!(o, "crumb {} {}", c.elided, c.segments.iter().map(|(n, s)| format!("{}:{s} / ", n.0)).collect::<String>()).unwrap();
        }
        if a.gutter_w() > 0 {
            writeln!(o, "margin {}", a.margin_rows().iter().map(|(b, d, h)| format!("{}.{d}.{h} ", b.0)).collect::<String>()).unwrap();
        }
        self.home(o);
        if self.look.on { self.look.draw(&self.app, o) }
    }

    fn panes(&self, o: &mut String) {
        let a = &self.app;
        writeln!(o, "pane {} blocked {:?} closer {} rows {} hovered {:?} next {:?}", pane_name(a.pane()), a.blocked_pane().map(|b| b.0), a.pane_closer().is_some(), a.pane_rows(), a.hovered_link().map(|l| l.0), a.next_code_block(1).map(|b| b.0)).unwrap();
        if let carrel::app::Mode::Search { input, saved, .. } = &a.mode {
            text(o, "prompt", Some(input));
            writeln!(o, "saved {saved}").unwrap();
        }
        if let Some(p) = &a.outline {
            writeln!(o, "outline {} {} {:?}", p.selected, p.filter, a.outline_matches().iter().map(|b| b.0).collect::<Vec<_>>()).unwrap();
        }
        if let Some(h) = &a.help { writeln!(o, "help {} {}", h.scroll, h.filter).unwrap() }
        if let Some(m) = &a.menu {
            let z = m.zone(a.cols, a.menu_rows());
            writeln!(o, "menu {:?} {} at {},{} {}x{} {}", m.selected, m.top, z.x, z.y, z.w, z.h,
                m.items.iter().map(|i| format!("[{}|{}|{}]", i.label, i.accel, i.pickable())).collect::<String>()).unwrap();
        }
        if let Some(n) = a.mark_list { writeln!(o, "marklist {n}").unwrap() }
        if let Some(n) = a.settings {
            writeln!(o, "settings {n} {}", app::settings_rows(a).iter().map(|r| format!("[{}|{}]", r.label, r.value)).collect::<String>()).unwrap();
        }
        if let Some(b) = &a.backlinks { writeln!(o, "backlinks {} {} {}", b.selected, b.rows.len(), b.done).unwrap() }
        if let Some(f) = &a.forward {
            writeln!(o, "forward {}", f.selected).unwrap();
            for r in &f.rows { writeln!(o, "  {} {:?} {:?}", r.dest, r.label.is_some().then(|| r.label.clone().unwrap().len()), r.target.as_deref().map(Shown)).unwrap() }
        }
        if a.info {
            for l in a.info_lines() {
                // The minute the file was written in, which passes: the last row.
                if l.contains("last changed") { break }
                writeln!(o, "  {l}").unwrap()
            }
            writeln!(o, "info {:?}", a.info_size()).unwrap();
        }
        if let Some(b) = a.lightbox { writeln!(o, "lightbox {}", b.0).unwrap() }
        if let Some(p) = &a.peek {
            let z = p.zone(&a.doc, a.peek_fit(), a.cols, a.peek_page());
            let v = p.view(&a.doc, a.peek_fit(), a.cols, a.peek_page());
            writeln!(o, "peek {} {},{} {}x{} above {} below {} drawn {} scrolls {:?} {}", p.def, z.x, z.y, z.w, z.h, v.above, v.below, a.peek_drawn(), a.peek_scrolls(),
                v.lines.iter().map(|l| l.row.as_ref().map_or("- ".into(), |r| format!("{}-{} ", r.doc.start, r.doc.end))).collect::<String>()).unwrap();
        }
        let n = &a.notes;
        writeln!(o, "notes {} pane {:?} at {:?}", n.title(), n.pane, n.current).unwrap();
        for e in &n.entries { write!(o, "  {:?} ", e.range.as_ref().map(|r| (r.start, r.end))).unwrap(); quoted(o, &e.quote); quoted(o, &e.note); o.push('\n') }
        if let Some(d) = &n.draft { write!(o, "draft {:?} {} ", d.entry, d.cursor).unwrap(); quoted(o, &d.text); o.push('\n') }
    }

    fn home(&self, o: &mut String) {
        let Some(h) = self.app.home() else { return };
        writeln!(o, "root {} mode {:?} sel {} top {} sort {} scan {} {}", h.root.display(), h.mode, h.selected, h.top, h.sort.name(), h.scanning, h.unreadable).unwrap();
        text(o, "homenote", h.note.as_deref());
        writeln!(o, "filter {} query {} hits {} {} {}", h.filter, h.query, h.hits.len(), h.hit_selected, h.grep_done).unwrap();
        for &i in h.filtered.iter().take(30) { write!(o, "[{}]", h.label_for(&h.entries[i])).unwrap() }
        writeln!(o, " of {} {}", h.filtered.len(), h.entries.len()).unwrap();
        for r in &h.resume { write!(o, "resume {} {} {:?} ", r.path.display(), r.percent, r.minutes_left).unwrap() }
        writeln!(o, "places {}", h.places.iter().map(|p| format!("{} ", p.display())).collect::<String>()).unwrap();
        if h.mode == carrel::home::HomeMode::Picker {
            let p = &h.picker;
            writeln!(o, "picker {} {} {} in {}: {}", p.selected, p.top, p.typed, p.browsing.display(), p.roots.iter().map(|p| format!("{} ", p.display())).collect::<String>()).unwrap();
        }
        let _ = &self.docs;
        let _ = LinkId(0);
        let _ = matches!(self.app.screen, Screen::Reader);
    }
}

/// A path, in quotes and with nothing escaped.
struct Shown<'a>(&'a Path);
impl std::fmt::Debug for Shown<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "\"{}\"", self.0.display()) }
}

fn text(o: &mut String, name: &str, s: Option<&str>) {
    if let Some(s) = s {
        write!(o, "{name} ").unwrap();
        quoted(o, s);
        o.push('\n');
    }
}

fn pane_name(p: Option<Pane>) -> String { p.map_or_else(|| "none".into(), |p| format!("{p:?}")) }

/// What someone waits for, over one document: the best of 15.
/// Frames of one document: the first there is, one drawn again, those of pages
/// not seen before, and one with a search.
fn time_frames(src: &str) {
    let mut a = App::new("t.md".into(), Document::parse(src), 120, 40);
    let mut look = Look::default();
    let one = |a: &App, look: &mut Look| {
        let t = std::time::Instant::now();
        look.time(a);
        t.elapsed().as_nanos() as f64 / 1000.0
    };
    println!("the first frame: {} us", one(&a, &mut look));
    println!("a frame again: {} us", (0..15).map(|_| one(&a, &mut look)).fold(f64::MAX, f64::min));
    let r = a.layout.total_rows() / 2;
    app::update(&mut a, A::ScrollTo(r));
    let mut all = 0.0;
    for _ in 0..200 {
        app::update(&mut a, A::Scroll(carrel::action::Span::Page, 1));
        all += one(&a, &mut look);
    }
    println!("a page not seen: {} us", all / 200.0);
    println!("a frame again: {} us", (0..15).map(|_| one(&a, &mut look)).fold(f64::MAX, f64::min));
    a.matches = Some(carrel_core::search(&a.doc, "e", false));
    println!("a frame of matches: {} us", (0..15).map(|_| one(&a, &mut look)).fold(f64::MAX, f64::min));
}

pub fn time_app(src: &str) {
    time_frames(src);
    let mut a = App::new("t.md".into(), Document::parse(src), 80, 40);
    let best = |name: &str, a: &mut App, before: &dyn Fn(&mut App), f: &dyn Fn(&mut App)| {
        let mut best = u128::MAX;
        for _ in 0..15 {
            before(a);
            let t = std::time::Instant::now();
            f(a);
            best = best.min(t.elapsed().as_nanos());
        }
        println!("{name}: {} us", best as f64 / 1000.0);
    };
    let top = |a: &mut App| { app::update(a, A::GoToStart); };
    let mid = |a: &mut App| { let r = a.layout.total_rows() / 2; app::update(a, A::ScrollTo(r)); };
    best("resize", &mut a, &|a| { mid(a); a.on_resize(80, 40) }, &|a| a.on_resize(120, 40));
    best("a row down", &mut a, &mid, &|a| { app::update(a, A::Scroll(carrel::action::Span::Line, 1)); });
    best("to the end", &mut a, &top, &|a| { app::update(a, A::GoToEnd); });
    best("a letter of a search", &mut a, &|a| { app::update(a, A::Dismiss); app::update(a, A::SearchOpen(Direction::Forward)); app::update(a, A::SearchKey(SearchKey::Char('t'))); app::update(a, A::SearchKey(SearchKey::Char('h'))); }, &|a| { app::update(a, A::SearchKey(SearchKey::Char('e'))); });
    app::update(&mut a, A::SearchKey(SearchKey::Accept));
    best("the next match", &mut a, &|_| {}, &|a| { app::update(a, A::MatchStep(1)); });
    best("the next block", &mut a, &mid, &|a| { app::update(a, A::BlockStep(1)); });
    best("fold a section", &mut a, &|a| { app::update(a, A::UnfoldAll); mid(a) }, &|a| { app::update(a, A::FoldToggle); });
    best("fold all", &mut a, &|a| { app::update(a, A::UnfoldAll); }, &|a| { app::update(a, A::FoldAll); });
    app::update(&mut a, A::UnfoldAll);
    best("a bookmark", &mut a, &mid, &|a| { app::update(a, A::MarkToggle); });
    best("the outline", &mut a, &|a| { app::update(a, A::PaneClose); }, &|a| { app::update(a, A::OutlineToggle); });
    app::update(&mut a, A::PaneClose);
    let more = format!("A new first line.\n\n{src}\nAnd a new last one.\n");
    best("reload", &mut a, &|a| { a.reload_from(src); mid(a); }, &|a| a.reload_from(&more));
    best("a status row", &mut a, &mid, &|a| { std::hint::black_box(carrel::footer::of(a)); std::hint::black_box((a.permille(), a.minutes_left())); });
}
