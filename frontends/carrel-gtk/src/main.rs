//! The desktop reader: a GTK window around a passive WebKit page.
//!
//! The page is built by `carrel-core`'s HTML emitter and runs no script of
//! its own. Search, links, the outline and reading positions are decided in
//! Rust (`reading.rs`); the one script the application injects
//! (`controller.js`, in an isolated world) only paints highlights, scrolls,
//! and reports what is at the top of the view.

mod desk;
mod fold;
mod library;
mod look;
mod motion;
mod positions;
mod print;
mod reading;
mod room;
mod split;
mod stage;
mod tree;

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use carrel_core::{DocByte, Matches, html};
use gtk4::{self as gtk, gdk, gio, glib, graphene, prelude::*};
use reading::{Heading, LinkAction, Opened};
use room::Room;
use split::Split;
use stage::{Stage, Turn};
use webkit6::{
    NavigationPolicyDecision, PolicyDecisionType, UserContentInjectedFrames, UserScript,
    UserScriptInjectionTime, WebView,
    prelude::{PolicyDecisionExt, WebViewExt},
};

/// The isolated script world the controller lives in.
const WORLD: &str = "carrel";
const CONTROLLER: &str = include_str!("controller.js");
/// More hits than this are counted but not painted, all but the current
/// one: one letter in a large document is hundreds of thousands of ranges,
/// and every one goes to the page in a single script.
const MAX_PAINTED: usize = 20_000;

thread_local! {
    /// The size of the page's text in percent, the same in every window.
    static ZOOM: Cell<i32> = const { Cell::new(100) };
}

struct Widgets {
    window: gtk::ApplicationWindow,
    web: WebView,
    outline: gtk::ListBox,
    drawer_toggle: gtk::ToggleButton,
    split: Split,
    /// The drawer's two sides: the folder, and the document's headings.
    sides: gtk::Stack,
    folder_tab: gtk::ToggleButton,
    headings_tab: gtk::ToggleButton,
    /// The home page and the reader.
    pages: gtk::Stack,
    stage: Stage,
    /// What the stage lies over, and takes its pictures of.
    floor: gtk::Box,
    where_name: gtk::Label,
    where_inside: gtk::Label,
    /// Buttons only a document has a use for.
    reading_only: Vec<gtk::Widget>,
    lamp: gtk::Button,
    ribbon: print::Ribbon,
    slip: gtk::Revealer,
    slip_text: gtk::Label,
    find_bar: gtk::SearchBar,
    find_entry: gtk::SearchEntry,
    find_count: gtk::Label,
    status: gtk::Label,
}

#[derive(Default)]
struct State {
    opened: Option<Opened>,
    /// The folder links and images may reach without asking.
    root: PathBuf,
    headings: Vec<Heading>,
    /// Documents left by following a link: where, and the byte at the top.
    history: Vec<(PathBuf, u32, PathBuf)>,
    request: u32,
    page_id: u32,
    opening: bool,
    changed_during_read: bool,
    cancel: gio::Cancellable,
    page_uri: Option<String>,
    closed: bool,
    lamp_listener: Option<u64>,
    /// The doc byte at the top of the view, as the page last reported it.
    top: u32,
    permille: u16,
    matches: Option<Matches>,
    /// The page's text nodes matched the segment table when it loaded.
    mapped: bool,
    /// Where to put the view once the page is ready: a byte, and how far
    /// down the window it should sit.
    pending: Option<(u32, f64)>,
    monitor: Option<gio::FileMonitor>,
    reload: Option<glib::SourceId>,
    note: Option<glib::SourceId>,
    /// The home page is showing, not a document.
    home: bool,
    /// Whether the drawer is out, on the home page and beside a document.
    /// `None` until someone says: then the window chooses.
    drawer_home: Option<bool>,
    drawer_reading: Option<bool>,
    /// The drawer was called out over the page of a narrow window. That is
    /// a look, not a choice: it is put away with the next page.
    peek: bool,
    /// The address of the one page load this reader has started and WebKit
    /// has not yet asked about. Only that navigation is allowed through.
    expect: Option<String>,
}

enum Navigation {
    Choose,
    Follow(Option<String>),
    Back { at: u32, root: PathBuf },
    Reload { asked: bool },
}

struct Reader {
    writer: Rc<RefCell<positions::Writer>>,
    w: Widgets,
    room: Rc<Room>,
    s: RefCell<State>,
}

impl Reader {
    /// Say `text` on a slip of paper that comes up for a few seconds.
    fn note(self: &Rc<Self>, text: &str) {
        if self.s.borrow().closed {
            return;
        }
        self.w.slip_text.set_label(text);
        self.w.slip.set_visible(true);
        self.w.slip.set_reveal_child(true);
        if let Some(id) = self.s.borrow_mut().note.take() {
            id.remove();
        }
        let me = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_secs(5), move || {
            if let Some(me) = me.upgrade() {
                me.s.borrow_mut().note = None;
                me.w.slip.set_reveal_child(false);
            }
        });
        self.s.borrow_mut().note = Some(id);
    }

    /// The status line when nothing else is being said: how far, and how
    /// long is left.
    fn idle_status(&self) {
        let s = self.s.borrow();
        if s.opening {
            return;
        }
        let Some(o) = s.opened.as_ref() else {
            self.w.status.set_label("");
            return;
        };
        self.w
            .status
            .set_label(&reading::progress(o.words, s.permille));
        self.w.ribbon.set(s.permille);
    }

    /// Load a page this reader built. Its address is remembered so that the
    /// navigation it causes, and no other, is let through.
    fn load(&self, html: &str, base: Option<&str>) {
        self.s.borrow_mut().expect = Some(base.unwrap_or("about:blank").to_string());
        self.w.web.load_html(html, base);
    }

    fn js(&self, script: &str) {
        let s = self.s.borrow();
        if s.closed {
            return;
        }
        // A call queued for an old WebKit page can reach its successor.
        let guarded = if s.page_uri.is_some() {
            format!(
                "if (location.search === '?carrel-page={}') {{ {script} }}",
                s.page_id
            )
        } else {
            script.to_owned()
        };
        drop(s);
        self.w
            .web
            .evaluate_javascript(&guarded, Some(WORLD), None, gio::Cancellable::NONE, |_| ());
    }

    /// Put doc byte `at` `frac` of the way down the view — now if the page
    /// is ready, else as soon as it is.
    fn scroll_to(&self, at: u32, frac: f64) {
        let point = {
            let mut s = self.s.borrow_mut();
            if !s.mapped {
                s.pending = Some((at, frac));
                return;
            }
            s.opened.as_ref().and_then(|o| reading::point_of(o, at))
        };
        if let Some((seg, off)) = point {
            self.js(&format!("carrel.to({seg},{off},{frac})"));
        }
    }

    fn jump(self: &Rc<Self>, at: u32) {
        if self.s.borrow().opening {
            let (id, _) = self.begin_request();
            self.finish_request(id);
            self.idle_status();
        }
        self.scroll_to(at, 0.0);
    }

    fn queue_position(self: &Rc<Self>) {
        let s = self.s.borrow();
        let Some(o) = s.opened.as_ref() else { return };
        let snapshot = positions::Snapshot {
            path: o.path.clone(),
            doc: o.doc.clone(),
            top: s.top,
            permille: s.permille,
            words: o.words,
        };
        drop(s);
        positions::Writer::enqueue(self, snapshot);
    }

    /// Invalidate older reads, dialogs and queued monitor reloads together.
    fn begin_request(&self) -> (u32, gio::Cancellable) {
        let mut s = self.s.borrow_mut();
        s.request = s.request.wrapping_add(1);
        s.opening = true;
        if let Some(id) = s.reload.take() {
            id.remove();
        }
        let old = std::mem::take(&mut s.cancel);
        let result = (s.request, s.cancel.clone());
        drop(s);
        old.cancel();
        result
    }

    fn finish_request(self: &Rc<Self>, id: u32) -> bool {
        let mut s = self.s.borrow_mut();
        if s.closed || s.request != id {
            return false;
        }
        s.opening = false;
        let changed = std::mem::take(&mut s.changed_during_read);
        drop(s);
        if changed {
            self.schedule_reload();
        }
        true
    }

    fn open(self: &Rc<Self>, path: PathBuf, intent: Navigation) {
        if self.s.borrow().closed {
            return;
        }
        let path = std::path::absolute(&path).unwrap_or(path);
        let (request, cancel) = self.begin_request();
        let recent = self.writer.borrow().latest(&path);
        let (prior_root, previous) = {
            let s = self.s.borrow();
            (
                s.root.clone(),
                s.opened.as_ref().map(|o| (o.doc.clone(), s.top)),
            )
        };
        let said = self.s.borrow_mut().note.take();
        if let Some(id) = said {
            id.remove();
            self.w.slip.set_reveal_child(false);
        }
        if !matches!(intent, Navigation::Reload { .. }) {
            self.w
                .status
                .set_label(&format!("Opening {}…", reading::shown(&path)));
        }
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let file = path.clone();
            let read = gio::spawn_blocking(move || {
                let root = match &intent {
                    Navigation::Choose => folder_of(&file),
                    Navigation::Back { root, .. } => root.clone(),
                    _ => prior_root,
                };
                if cancel.is_cancelled() {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                let src = reading::read(&file)?;
                if cancel.is_cancelled() {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                let opened = reading::open(&file, &src, &root);
                if cancel.is_cancelled() {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                let land = match &intent {
                    Navigation::Back { at, .. } => *at,
                    Navigation::Reload { .. } => previous
                        .map(|(doc, top)| {
                            carrel_state::state::Place::kept(&doc, DocByte(top))
                                .resolve(&opened.doc)
                                .0
                        })
                        .unwrap_or(0),
                    _ if recent.is_some() => recent
                        .and_then(|s| s.place())
                        .map_or(0, |p| p.resolve(&opened.doc).0),
                    _ => carrel_state::state::state_dir()
                        .and_then(|dir| carrel_state::state::load_position_in(&dir, &file))
                        .map_or(0, |p| p.resolve(&opened.doc).0),
                };
                Ok::<_, std::io::Error>((opened, root, land, intent))
            })
            .await;
            let Some(me) = me.upgrade().filter(|me| me.finish_request(request)) else {
                return;
            };
            match read {
                Ok(Ok((opened, root, land, intent))) => {
                    // A reload is the file's doing, not the reader's.
                    if !matches!(intent, Navigation::Reload { .. }) {
                        me.remember(&opened.path);
                    }
                    me.show(opened, root, land, intent);
                }
                Ok(Err(e)) => me.failed(&reading::cannot_open(&path, &e)),
                Err(_) => me.failed("Opening the document failed."),
            }
        });
    }

    fn show(self: &Rc<Self>, opened: Opened, root: PathBuf, mut land: u32, intent: Navigation) {
        positions::Writer::flush(&self.writer, &self.w.window);
        // Coming from the home page the card is already growing; between
        // documents, the one leaving stays up until the next is painted.
        if !self.s.borrow().home && self.s.borrow().opened.is_some() {
            self.w.stage.hold(
                &self.w.pages,
                match intent {
                    Navigation::Reload { .. } => Turn::Stay,
                    Navigation::Back { .. } => Turn::Back,
                    _ => Turn::Onward,
                },
            );
        }
        if let Navigation::Follow(Some(fragment)) = &intent {
            if let Some(at) = carrel_state::links::fragment_target(&opened.doc, fragment) {
                land = at;
            } else {
                self.note(&format!(
                    "No heading #{} in this document.",
                    carrel_state::clip::line(fragment)
                ));
            }
        }
        {
            let mut s = self.s.borrow_mut();
            if matches!(intent, Navigation::Back { .. }) {
                s.history.pop();
            }
            if !matches!(intent, Navigation::Reload { .. }) {
                if let Some(id) = s.reload.take() {
                    id.remove();
                }
                s.matches = None;
            }
            // A document opened from the home page is a fresh start: Back
            // goes home from it, not to whatever was read before.
            if s.home && matches!(intent, Navigation::Choose) {
                s.history.clear();
            } else if matches!(intent, Navigation::Choose | Navigation::Follow(_))
                && let Some(old) = s.opened.as_ref()
            {
                let entry = (old.path.clone(), s.top, s.root.clone());
                s.history.push(entry);
            }
            s.page_id = s.page_id.wrapping_add(1);
            s.root = root;
            s.headings = reading::outline(&opened.doc);
            s.top = land;
            s.permille = 0;
            s.mapped = false;
            s.pending = Some((land, 0.0));
            s.opened = Some(opened);
        }
        self.fill_outline();
        self.go_reading();
        self.watch();
        let s = self.s.borrow();
        let o = s.opened.as_ref().expect("just set");
        let name = o.path.file_name().map_or_else(
            || reading::shown(&o.path),
            |n| n.to_string_lossy().into_owned(),
        );
        self.w.window.set_title(Some(&format!("{name} — Carrel")));
        self.w
            .where_name
            .set_label(&carrel_state::clip::line(&name));
        self.w.where_inside.set_label(
            &o.path
                .parent()
                .map_or_else(String::new, library::place_path),
        );
        self.w.where_inside.set_visible(true);
        self.room.tree.set_current(Some(&o.path));
        let base = format!("{}?carrel-page={}", reading::file_uri(&o.path), s.page_id);
        let html = reading::document_html(o, look::is_lit());
        drop(s);
        self.s.borrow_mut().page_uri = Some(base.clone());
        self.load(&html, Some(&base));
        if let Navigation::Reload { asked } = intent {
            self.note(if asked {
                "Reloaded."
            } else {
                "Reloaded — the file changed on disk."
            });
        }
        self.w.web.grab_focus();
    }

    /// A document would not open. Say why; and when nothing was open
    /// before, go to the home page rather than leave an empty window.
    fn failed(self: &Rc<Self>, why: &str) {
        debug(why);
        self.w.stage.cancel();
        self.note(why);
        if self.s.borrow().opened.is_none() && !self.s.borrow().home {
            self.go_home();
        }
        self.idle_status();
    }

    /// Write down that `path` was opened, off the UI thread. A list of what
    /// was viewed is not worth a word when it cannot be kept.
    fn remember(&self, path: &Path) {
        let path = path.to_path_buf();
        let hold = self.w.window.application().map(|app| app.hold());
        glib::spawn_future_local(async move {
            let _hold = hold;
            let done = gio::spawn_blocking(move || {
                carrel_state::state::state_dir()
                    .map_or(Ok(()), |d| carrel_state::state::note_viewed_in(&d, &path))
            })
            .await;
            if let Ok(Err(e)) = done {
                eprintln!("carrel-gtk: could not note the document as viewed: {e}");
            }
        });
    }

    /// Bring the reader up in place of the home page.
    fn go_reading(&self) {
        {
            let mut s = self.s.borrow_mut();
            if s.home && !self.w.split.is_narrow() {
                // The drawer stays as it was, so the page opens beside it.
                s.drawer_reading = Some(self.w.split.is_shown());
            }
            s.home = false;
        }
        self.w.pages.set_visible_child_name("reader");
        self.sync_chrome();
    }

    /// Put the document away and go to the home page. It shrinks back into
    /// the card it will be found on.
    fn go_home(self: &Rc<Self>) {
        if self.s.borrow().closed || self.s.borrow().home {
            self.room.look();
            return;
        }
        let had = self.s.borrow().opened.is_some();
        let page = had.then(|| stage::picture(&self.w.pages));
        if self.s.borrow().opening {
            // Whatever was on its way in is not wanted any more.
            let (id, _) = self.begin_request();
            self.finish_request(id);
        }
        self.w.find_bar.set_search_mode(false);
        // Until the page has loaded, how far it was read is not known here,
        // and what was saved stands.
        if self.s.borrow().mapped {
            self.queue_position();
        }
        positions::Writer::flush(&self.writer, &self.w.window);
        {
            let mut s = self.s.borrow_mut();
            s.home = true;
            s.peek = false;
            // Nobody is reading the file now: opening it again reads it
            // again, and until then its changes are not news.
            if let Some(monitor) = s.monitor.take() {
                monitor.cancel();
            }
            if let Some(id) = s.reload.take() {
                id.remove();
            }
        }
        self.w.pages.set_visible_child_name("home");
        self.w.window.set_title(Some("Carrel"));
        self.w.where_name.set_label("Carrel");
        self.w.where_inside.set_visible(false);
        self.room.tree.set_current(None);
        self.sync_chrome();
        if self.room.is_open() {
            self.room.look();
        } else {
            self.room.enter(carrel_state::config::load_root());
        }
        self.side(true);
        if let Some(page) = page {
            self.w
                .stage
                .close_into(page, &self.w.pages, self.landing(), look::page_inks());
        }
        self.room
            .desk
            .root
            .child_focus(gtk::DirectionType::TabForward);
    }

    /// Where on the stage a closing page goes: the big card, or, when that
    /// is out of sight, the middle of the window.
    fn landing(&self) -> graphene::Rect {
        let (w, h) = (self.w.floor.width(), self.w.floor.height());
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (w as f32, h as f32);
        self.room
            .desk
            .reading_card()
            .and_then(|c| c.compute_bounds(&self.w.floor))
            .filter(|r| r.width() > 40.0 && r.y() + r.height() > 0.0 && r.y() < h)
            .unwrap_or_else(|| graphene::Rect::new(w * 0.3, h * 0.3, w * 0.4, h * 0.4))
    }

    /// Everything around the page that depends on which page it is.
    fn sync_chrome(&self) {
        let (home, drawer, headings) = {
            let s = self.s.borrow();
            let headings = s.headings.len() >= 2;
            let drawer = if self.w.split.is_narrow() {
                s.peek
            } else if s.home {
                s.drawer_home.unwrap_or(true)
            } else {
                s.drawer_reading.unwrap_or(headings)
            };
            (s.home, drawer, headings)
        };
        for w in &self.w.reading_only {
            w.set_visible(!home);
        }
        self.w.headings_tab.set_visible(!home);
        self.w.headings_tab.set_sensitive(headings);
        self.sync_back(!home);
        self.w.split.show_drawer(drawer);
        self.w.drawer_toggle.set_active(drawer);
    }

    /// Show or hide the drawer because someone asked.
    fn choose_drawer(self: &Rc<Self>, shown: bool) {
        {
            let mut s = self.s.borrow_mut();
            if self.w.split.is_narrow() {
                s.peek = shown;
            } else if s.home {
                s.drawer_home = Some(shown);
            } else {
                s.drawer_reading = Some(shown);
            }
        }
        if shown && self.w.sides.visible_child_name().as_deref() == Some("folder") {
            self.side(true);
        }
        self.sync_chrome();
    }

    /// Turn the drawer to its folder side or its headings. This is the only
    /// way to the folder side, because the folder may not have been walked
    /// yet: a window opened on one file has no need to.
    fn side(self: &Rc<Self>, folder: bool) {
        let name = if folder { "folder" } else { "headings" };
        self.w.sides.set_visible_child_name(name);
        self.w.folder_tab.set_active(folder);
        self.w.headings_tab.set_active(!folder);
        if !folder || self.room.is_open() {
            return;
        }
        // The folder last chosen, unless the document on screen is outside
        // it: then the folder that is read in.
        let saved = carrel_state::config::load_root();
        let real = saved
            .as_ref()
            .map(|r| r.canonicalize().unwrap_or_else(|_| r.clone()));
        let s = self.s.borrow();
        let own = s
            .opened
            .as_ref()
            .filter(|o| !real.as_ref().is_some_and(|r| o.path.starts_with(r)))
            .and_then(|o| {
                if s.root.is_dir() {
                    Some(s.root.clone())
                } else {
                    o.path.parent().map(Path::to_path_buf)
                }
            });
        drop(s);
        self.room.enter(own.or(saved));
    }

    /// Read in `root` from now on, here and in the terminal reader.
    fn choose_root(self: &Rc<Self>, root: PathBuf) {
        self.room.enter(Some(root.clone()));
        self.side(true);
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let kept = gio::spawn_blocking(move || {
                let dir = carrel_state::config::config_dir()
                    .ok_or_else(|| std::io::Error::other("there is no config folder"))?;
                carrel_state::config::save_root_in(&dir, &root)?;
                carrel_state::config::add_place_in(&dir, &root)
            })
            .await;
            if let (Ok(Err(e)), Some(me)) = (kept, me.upgrade()) {
                me.note(&format!("This folder will not be remembered: {e}."));
            }
        });
    }

    /// Open `path` from the home page or the drawer, out of the widget that
    /// was pressed.
    fn open_from(self: &Rc<Self>, path: PathBuf, from: &gtk::Widget) {
        let already = self
            .s
            .borrow()
            .opened
            .as_ref()
            .is_some_and(|o| o.path == path);
        if already && !self.s.borrow().home {
            if self.s.borrow().opening {
                // Another was on its way in: this click takes that back.
                let (id, _) = self.begin_request();
                self.finish_request(id);
                self.w.stage.cancel();
                self.idle_status();
            }
            self.w.web.grab_focus();
            return;
        }
        if self.s.borrow().home {
            self.w
                .stage
                .open_from(from, &self.w.pages, look::page_inks());
        }
        if self.w.split.covers() {
            self.choose_drawer(false);
        }
        self.open(path, Navigation::Choose);
    }

    /// Put the keyboard in the drawer's filter.
    fn filter(self: &Rc<Self>) {
        self.choose_drawer(true);
        self.side(true);
        self.room.tree.filter.grab_focus();
    }

    /// Turn the lamp on or off: the new light spreads from where it was
    /// pressed, over the window as it was.
    fn turn_lamp(self: &Rc<Self>, from: &gtk::Widget) {
        let lit = !look::is_lit();
        // Ctrl+L comes from no button: the light then comes from the lamp
        // in sight, on the desk if that is where we are.
        let desk = &self.room.desk.lamp;
        let (source, (x, y)): (gtk::Widget, _) = if desk.area.is_mapped() {
            (desk.area.clone().upcast(), desk.bulb())
        } else {
            let middle = (
                f64::from(from.width()) / 2.0,
                f64::from(from.height()) / 2.0,
            );
            (from.clone(), middle)
        };
        #[allow(clippy::cast_possible_truncation)]
        let at = source
            .compute_point(&self.w.floor, &graphene::Point::new(x as f32, y as f32))
            .unwrap_or_else(|| graphene::Point::new(0.0, 0.0));
        let before = stage::picture(&self.w.floor);
        look::set_lit(lit);
        self.w.stage.light(before, at);
        glib::spawn_future_local(async move {
            let kept = gio::spawn_blocking(move || {
                carrel_state::config::config_dir().map_or(Ok(()), |d| {
                    carrel_state::config::save_gtk_in(&d, "lamp", if lit { "on" } else { "off" })
                })
            })
            .await;
            if let Ok(Err(e)) = kept {
                eprintln!("carrel-gtk: could not remember the lamp: {e}");
            }
        });
    }

    /// Set the size of the page's text, in percent.
    fn zoom(self: &Rc<Self>, step: i32) {
        let now = ZOOM.get();
        let to = if step == 0 {
            100
        } else {
            (now + step * 10).clamp(60, 250)
        };
        ZOOM.set(to);
        self.w.web.set_zoom_level(f64::from(to) / 100.0);
        self.w.status.set_label(&format!("Text at {to}%"));
        // Growing text pushes the page about: stay with what was at the top.
        let top = self.s.borrow().top;
        if top > 0 {
            self.scroll_to(top, 0.0);
        }
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || {
                carrel_state::config::config_dir()
                    .map(|d| carrel_state::config::save_gtk_in(&d, "zoom", &to.to_string()))
            })
            .await;
        });
    }

    /// Back is offered exactly when there is somewhere to go. The button
    /// follows its action, so the action is what gets switched.
    fn sync_back(&self, enabled: bool) {
        if let Some(action) = self
            .w
            .window
            .lookup_action("back")
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(enabled);
        }
    }

    /// The page finished loading: check the map, land, repaint any search.
    fn page_ready(self: &Rc<Self>) {
        debug("page_ready");
        let (lengths, id) = {
            let s = self.s.borrow();
            let Some(o) = s.opened.as_ref() else { return };
            (json_list(o.utf16.iter()), s.page_id)
        };
        let me = Rc::downgrade(self);
        self.w.web.evaluate_javascript(
            &format!("carrel.ready({lengths},{id})"),
            Some(WORLD),
            None,
            gio::Cancellable::NONE,
            move |result| {
                let Some(me) = me.upgrade().filter(|me| !me.s.borrow().closed && me.s.borrow().page_id == id) else { return };
                debug(&format!("ready: {:?}", result.as_ref().map(|v| v.to_str().to_string())));
                let ok = result.is_ok_and(|v| v.to_boolean());
                me.s.borrow_mut().mapped = ok;
                if !ok {
                    me.note("This page did not match its text, so find, the outline and links within it cannot move the view. Ctrl+R reloads it.");
                }
                let pending = me.s.borrow_mut().pending.take();
                if let Some((at, frac)) = pending.filter(|&(at, _)| at > 0) {
                    me.scroll_to(at, frac);
                }
                // After the scroll, so that what is uncovered is the place
                // the reader left, already drawn.
                me.js("carrel.painted()");
                // Say where the view is now: a page that fits the window
                // never scrolls, and would otherwise never report at all.
                if ok {
                    me.js("carrel.report()");
                }
                let query = me.w.find_entry.text();
                if me.w.find_bar.is_search_mode() && !query.is_empty() {
                    me.search(&query, true);
                } else {
                    me.s.borrow_mut().matches = None;
                }
                me.idle_status();
            },
        );
    }

    fn receive_position(self: &Rc<Self>, value: &webkit6::javascriptcore::Value) {
        if value.object_get_property("pageId").map(|v| v.to_double())
            != Some(f64::from(self.s.borrow().page_id))
        {
            return;
        }
        let kind = value
            .object_get_property("kind")
            .map(|k| k.to_str().to_string());
        match kind.as_deref() {
            Some("top") => {}
            Some("painted") => {
                self.w.stage.page_ready();
                return;
            }
            // How far, many times a second while the page scrolls: only the
            // ribbon follows it. The place itself is the "top" report's.
            Some("far") => {
                if let Some(p) = value.object_get_property("permille")
                    && self.s.borrow().mapped
                {
                    self.w
                        .ribbon
                        .set(u16::try_from(p.to_int32().clamp(0, 1000)).unwrap_or(0));
                }
                return;
            }
            _ => return,
        }
        let at = value
            .object_get_property("at")
            .filter(|a| a.is_array())
            .and_then(|a| {
                let seg = a.object_get_property_at_index(0)?.to_int32();
                let off = a.object_get_property_at_index(1)?.to_int32();
                Some((u32::try_from(seg).ok()?, u32::try_from(off).ok()?))
            });
        let permille = value.object_get_property("permille").map_or(0, |p| {
            u16::try_from(p.to_int32().clamp(0, 1000)).unwrap_or(0)
        });
        self.page_moved(at, permille);
    }

    /// The page says what is at the top of the view.
    fn page_moved(self: &Rc<Self>, at: Option<(u32, u32)>, permille: u16) {
        let row = {
            let mut s = self.s.borrow_mut();
            // Before the page is checked against its map — or when it failed
            // the check — a report's node index means nothing here, and saving
            // it would write a wrong place into the file the terminal shares.
            if !s.mapped {
                return;
            }
            let Some(o) = s.opened.as_ref() else { return };
            let top = reading::top_after(s.top, at.and_then(|p| reading::byte_of(o, p)), permille);
            s.top = top;
            s.permille = permille.min(1000);
            reading::section_row(&s.headings, top)
        };
        self.queue_position();
        if self.s.borrow().closed {
            return;
        }
        self.idle_status();
        match row.and_then(|i| self.w.outline.row_at_index(i32::try_from(i).ok()?)) {
            Some(r) => self.w.outline.select_row(Some(&r)),
            None => self.w.outline.unselect_all(),
        }
    }

    fn fill_outline(self: &Rc<Self>) {
        while let Some(child) = self.w.outline.first_child() {
            self.w.outline.remove(&child);
        }
        let s = self.s.borrow();
        for h in &s.headings {
            let label = gtk::Label::new(Some(&h.title));
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_margin_start(10 + 14 * i32::from(h.level.saturating_sub(1)));
            label.set_margin_end(10);
            label.set_margin_top(4);
            label.set_margin_bottom(4);
            label.set_tooltip_text(Some(&h.title));
            if h.level == 1 {
                label.add_css_class("top");
            }
            self.w.outline.append(&label);
        }
        // Coming from the folder, its side of the drawer stays: someone
        // reading through a folder is in the middle of it.
        let turn = s.headings.len() < 2 || (s.home && self.w.split.is_shown());
        drop(s);
        if turn
            || self.w.sides.visible_child_name().as_deref() != Some("folder")
            || !self.room.is_open()
        {
            // Behind a closed drawer there is nobody to walk a folder for;
            // opening the drawer comes here again.
            if turn && !self.w.split.is_shown() {
                self.w.sides.set_visible_child_name("folder");
                self.w.folder_tab.set_active(true);
            } else {
                self.side(turn);
            }
        }
    }

    /// Run `query` over the document and paint it. `keep` holds the current
    /// match if it is still one, as a reload should; otherwise the first
    /// match at or below the top of the view is current.
    fn search(&self, query: &str, keep: bool) {
        let (count, script) = {
            let mut s = self.s.borrow_mut();
            let Some(o) = s.opened.as_ref() else {
                drop(s);
                let hint = if query.is_empty() {
                    ""
                } else {
                    "Open a document first"
                };
                self.w.find_count.set_label(hint);
                return;
            };
            if query.is_empty() {
                s.matches = None;
                (None, "carrel.mark([], null)".to_string())
            } else {
                let mut m = carrel_core::search(&o.doc, query, true);
                let old = s
                    .matches
                    .as_ref()
                    .and_then(|m| m.current.map(|i| m.ranges[i].clone()));
                let top = s.top;
                m.current = if m.is_empty() {
                    None
                } else if let Some(old) = old.filter(|_| keep) {
                    Some(
                        m.ranges
                            .partition_point(|r| r.start < old.start)
                            .min(m.len() - 1),
                    )
                } else {
                    Some(m.ranges.partition_point(|r| r.start < top) % m.len())
                };
                let script = mark_script(o, &m, s.mapped);
                let count = m
                    .position()
                    .map_or_else(|| "No matches".to_string(), |(i, n)| format!("{i} of {n}"));
                s.matches = Some(m);
                (Some(count), script)
            }
        };
        self.w.find_count.set_label(count.as_deref().unwrap_or(""));
        self.js(&script);
    }

    fn step(&self, forward: bool) {
        let (count, script) = {
            let mut s = self.s.borrow_mut();
            let State {
                opened,
                matches,
                mapped,
                ..
            } = &mut *s;
            match (opened.as_ref(), matches.as_mut()) {
                (Some(o), Some(m)) if !m.is_empty() => {
                    m.step(forward);
                    let count = m.position().map(|(i, n)| format!("{i} of {n}"));
                    let script = if *mapped {
                        Some(
                            m.current
                                .and_then(|i| reading::range_of(o, &m.ranges[i]))
                                .map_or_else(
                                    || "carrel.current(null)".into(),
                                    |[a, b, c, d]| format!("carrel.current([{a},{b},{c},{d}])"),
                                ),
                        )
                    } else {
                        None
                    };
                    (count, script)
                }
                _ => (None, None),
            }
        };
        if let Some(count) = count {
            self.w.find_count.set_label(&count);
        }
        if let Some(script) = script {
            self.js(&script);
        }
    }

    fn link(self: &Rc<Self>, id: u32) {
        let action = {
            let s = self.s.borrow();
            let Some(o) = s.opened.as_ref() else { return };
            reading::link_action(o, &s.root, id)
        };
        match action {
            LinkAction::Copy(url) => {
                self.w.window.clipboard().set_text(&url);
                self.note(&reading::copied_note(&url));
            }
            LinkAction::Jump(at) => self.jump(at),
            LinkAction::Nowhere(why) => self.note(&why),
            LinkAction::Open {
                path,
                fragment,
                outside: false,
            } => self.open(path, Navigation::Follow(fragment)),
            LinkAction::Open {
                path,
                fragment,
                outside: true,
            } => {
                let dialog = gtk::AlertDialog::builder()
                    .modal(true)
                    .message("Open a file outside this folder?")
                    .detail(format!(
                        "This link leads to {}, which is outside the folder you are reading.",
                        reading::shown(&path)
                    ))
                    .buttons(["Cancel", "Open"])
                    .cancel_button(0)
                    .default_button(0)
                    .build();
                let (id, cancel) = self.begin_request();
                let me = Rc::downgrade(self);
                dialog.choose(Some(&self.w.window), Some(&cancel), move |answer| {
                    let Some(me) = me.upgrade().filter(|me| me.finish_request(id)) else {
                        return;
                    };
                    me.idle_status();
                    if answer == Ok(1) {
                        me.open(path, Navigation::Follow(fragment));
                    }
                });
            }
        }
    }

    fn back(self: &Rc<Self>) {
        let entry = self.s.borrow().history.last().cloned();
        match entry {
            Some((path, at, root)) => self.open(path, Navigation::Back { at, root }),
            None => self.go_home(),
        }
    }

    /// Follow the file on disk: a write elsewhere re-reads it in place,
    /// keeping the paragraph at the top of the view.
    fn watch(self: &Rc<Self>) {
        let path = {
            let mut s = self.s.borrow_mut();
            if let Some(monitor) = s.monitor.take() {
                monitor.cancel();
            }
            match s.opened.as_ref() {
                Some(o) => o.path.clone(),
                None => return,
            }
        };
        let Ok(monitor) = gio::File::for_path(&path)
            .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        else {
            return;
        };
        let me = Rc::downgrade(self);
        let page_id = self.s.borrow().page_id;
        monitor.connect_changed(move |_, _, _, event| {
            let Some(me) = me.upgrade() else { return };
            if me.s.borrow().closed || me.s.borrow().page_id != page_id {
                return;
            }
            if me.s.borrow().opening {
                me.s.borrow_mut().changed_during_read = true;
                return;
            }
            if matches!(
                event,
                gio::FileMonitorEvent::Deleted | gio::FileMonitorEvent::MovedOut
            ) {
                // Often a save that writes a new file and renames it over the
                // old one: a change follows, and reloads. If none does, say so.
                me.note("The file was deleted or moved. This is the last version read.");
                return;
            }
            me.schedule_reload();
        });
        self.s.borrow_mut().monitor = Some(monitor);
    }

    fn schedule_reload(self: &Rc<Self>) {
        if let Some(id) = self.s.borrow_mut().reload.take() {
            id.remove();
        }
        let later = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_millis(250), move || {
            if let Some(me) = later.upgrade() {
                me.s.borrow_mut().reload = None;
                me.reload(false);
            }
        });
        self.s.borrow_mut().reload = Some(id);
    }

    /// Read the file again and show it in place. `asked` is Ctrl+R: say
    /// what happened even when nothing changed or the file is unreadable.
    fn reload(self: &Rc<Self>, asked: bool) {
        let idle = self.s.borrow().home || (self.s.borrow().opening && !asked);
        if idle {
            return;
        }
        let path = self.s.borrow().opened.as_ref().map(|o| o.path.clone());
        if let Some(path) = path {
            self.open(path, Navigation::Reload { asked });
        }
    }
}

/// The folder a document opened from outside is read in: its git work
/// tree when it is in one, so `docs/guide.md` can show `../assets/x.png`
/// from the same repository, else its own folder — except the home folder
/// itself, which would put every file the reader owns a link away without a
/// question: a loose file there is read in alone.
fn folder_of(path: &Path) -> PathBuf {
    let dir = path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = dir.canonicalize().unwrap_or(dir);
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.canonicalize().unwrap_or(h));
    for up in dir.ancestors() {
        if Some(up) == home.as_deref() {
            break;
        }
        if up.join(".git").exists() {
            return up.to_path_buf();
        }
    }
    if Some(&dir) == home.as_ref() {
        return dir.join(path.file_name().unwrap_or_default());
    }
    dir
}

/// A line on stderr when `CARREL_GTK_DEBUG` is set: what the page said.
fn debug(line: &str) {
    if std::env::var_os("CARREL_GTK_DEBUG").is_some() {
        eprintln!("carrel-gtk: {line}");
    }
}

fn json_list<'a>(values: impl Iterator<Item = &'a u32>) -> String {
    let mut out = String::from("[");
    for (i, v) in values.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&v.to_string());
    }
    out.push(']');
    out
}

/// The controller call that paints `m`: every hit as a page range, and the
/// current one. Hits in no text node (a gap) are left out.
fn mark_script(o: &Opened, m: &Matches, mapped: bool) -> String {
    if !mapped {
        return "carrel.mark([], null)".into();
    }
    let quad = |r: &std::ops::Range<u32>| {
        reading::range_of(o, r).map(|q| format!("[{},{},{},{}]", q[0], q[1], q[2], q[3]))
    };
    let all: Vec<String> = if m.len() > MAX_PAINTED {
        Vec::new()
    } else {
        m.ranges.iter().filter_map(quad).collect()
    };
    let current = m
        .current
        .and_then(|i| quad(&m.ranges[i]))
        .unwrap_or_else(|| "null".into());
    format!("carrel.mark([{}], {current})", all.join(","))
}

fn build(
    app: &gtk::Application,
    welcome: bool,
    writer: Rc<RefCell<positions::Writer>>,
) -> Rc<Reader> {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Carrel")
        .default_width(1180)
        .default_height(820)
        .build();
    window.add_css_class("carrel");

    let icon_button = |icon: &str, tip: &str| {
        let b = gtk::Button::from_icon_name(icon);
        b.set_tooltip_text(Some(tip));
        b.update_property(&[gtk::accessible::Property::Label(tip)]);
        b
    };
    let drawer_toggle = gtk::ToggleButton::builder()
        .icon_name("carrel-drawer-symbolic")
        .tooltip_text("Show or hide the sidebar (F9)")
        .build();
    drawer_toggle.update_property(&[gtk::accessible::Property::Label("Sidebar")]);
    let desk_button = icon_button("carrel-desk-symbolic", "Home (Alt+Home)");
    let back = icon_button(
        "carrel-back-symbolic",
        "Back to where you came from (Alt+Left)",
    );
    let find_button = icon_button("carrel-find-symbolic", "Find in this document (Ctrl+F)");
    let lamp = gtk::Button::from_icon_name("carrel-lamp-symbolic");
    let size = size_menu();
    let where_name = gtk::Label::new(Some("Carrel"));
    where_name.add_css_class("where");
    where_name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let where_inside = gtk::Label::new(None);
    where_inside.add_css_class("inside");
    where_inside.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    where_inside.set_visible(false);
    let title = gtk::Box::new(gtk::Orientation::Vertical, 0);
    title.set_valign(gtk::Align::Center);
    title.append(&where_name);
    title.append(&where_inside);
    let header = gtk::HeaderBar::new();
    header.set_title_widget(Some(&title));
    header.pack_start(&drawer_toggle);
    header.pack_start(&desk_button);
    header.pack_start(&back);
    header.pack_start(&open_menu());
    header.pack_end(&lamp);
    header.pack_end(&size);
    header.pack_end(&find_button);
    window.set_titlebar(Some(&header));
    let room = Room::new();

    let manager = webkit6::UserContentManager::new();
    manager.add_script(&UserScript::for_world(
        CONTROLLER,
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::End,
        WORLD,
        &[],
        &[],
    ));
    manager.register_script_message_handler("carrel", Some(WORLD));
    let web = WebView::builder().user_content_manager(&manager).build();
    if let Some(settings) = WebViewExt::settings(&web) {
        // The application's own script runs; anything in the document is
        // removed at parse — not that the emitter ever writes any.
        settings.set_enable_javascript(true);
        settings.set_enable_javascript_markup(false);
        settings.set_enable_developer_extras(false);
    }
    web.set_vexpand(true);
    web.set_hexpand(true);

    let find_entry = gtk::SearchEntry::new();
    find_entry.set_placeholder_text(Some("Find in document"));
    find_entry.set_width_chars(32);
    let find_count = gtk::Label::new(None);
    find_count.add_css_class("dim-label");
    find_count.set_width_chars(12);
    let previous = icon_button("carrel-up-symbolic", "Previous match (Shift+Enter)");
    let next = icon_button("carrel-down-symbolic", "Next match (Enter)");
    let find_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    find_row.append(&find_entry);
    find_row.append(&find_count);
    find_row.append(&previous);
    find_row.append(&next);
    let find_bar = gtk::SearchBar::new();
    find_bar.set_child(Some(&find_row));
    find_bar.connect_entry(&find_entry);
    find_bar.set_show_close_button(true);

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    status.add_css_class("status");

    let outline = gtk::ListBox::new();
    outline.set_selection_mode(gtk::SelectionMode::Single);
    outline.add_css_class("outline");
    outline.update_property(&[gtk::accessible::Property::Label("Headings")]);
    let outline_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&outline)
        .build();

    // The ribbon hangs over the page's right margin, and takes no clicks.
    let ribbon = print::Ribbon::new(0, 20);
    ribbon.area.set_halign(gtk::Align::End);
    ribbon.area.set_margin_end(22);
    let over_page = gtk::Overlay::new();
    over_page.set_child(Some(&web));
    over_page.add_overlay(&ribbon.area);

    let reading_column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    reading_column.add_css_class("reader");
    reading_column.append(&find_bar);
    reading_column.append(&over_page);
    reading_column.append(&status);

    let pages = gtk::Stack::new();
    pages.set_transition_type(gtk::StackTransitionType::None);
    pages.add_named(&reading_column, Some("reader"));
    pages.add_named(&room.desk.root, Some("home"));

    let folder_tab = gtk::ToggleButton::with_label("Folder");
    folder_tab.set_tooltip_text(Some("The documents in this folder (Ctrl+P)"));
    let headings_tab = gtk::ToggleButton::with_label("Headings");
    headings_tab.set_tooltip_text(Some("The headings of this document"));
    headings_tab.set_group(Some(&folder_tab));
    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    tabs.add_css_class("tabs");
    tabs.append(&folder_tab);
    tabs.append(&headings_tab);
    let place = gtk::MenuButton::new();
    place.add_css_class("shelf-name");
    let folder_side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    folder_side.append(&place);
    folder_side.append(&room.tree.root);
    let sides = gtk::Stack::new();
    sides.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
    sides.set_transition_duration(170);
    sides.set_vexpand(true);
    sides.add_named(&folder_side, Some("folder"));
    sides.add_named(&outline_scroll, Some("headings"));
    let drawer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    drawer.add_css_class("drawer");
    drawer.append(&tabs);
    drawer.append(&sides);

    let split = Split::new(&drawer, &pages);
    let floor = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // It has its own ground, so that a picture of it is not see-through.
    floor.add_css_class("floor");
    pages.add_css_class("floor");
    split.set_hexpand(true);
    split.set_vexpand(true);
    floor.append(&split);
    let stage = Stage::default();
    let slip_text = gtk::Label::new(None);
    slip_text.set_wrap(true);
    slip_text.set_max_width_chars(70);
    slip_text.add_css_class("slip");
    let slip = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::SlideUp)
        .transition_duration(190)
        .child(&slip_text)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::End)
        .can_target(false)
        .visible(false)
        .build();
    slip.connect_child_revealed_notify(|r| {
        if !r.is_child_revealed() && !r.reveals_child() {
            r.set_visible(false);
        }
    });
    let over = gtk::Overlay::new();
    over.set_child(Some(&floor));
    over.add_overlay(&stage);
    over.add_overlay(&slip);
    window.set_child(Some(&over));

    let reader = Rc::new(Reader {
        writer,
        w: Widgets {
            window: window.clone(),
            web: web.clone(),
            outline: outline.clone(),
            drawer_toggle: drawer_toggle.clone(),
            split,
            sides: sides.clone(),
            folder_tab: folder_tab.clone(),
            headings_tab: headings_tab.clone(),
            pages,
            stage,
            floor,
            where_name,
            where_inside,
            reading_only: vec![
                desk_button.clone().upcast(),
                back.clone().upcast(),
                find_button.clone().upcast(),
                size.upcast(),
            ],
            lamp: lamp.clone(),
            ribbon,
            slip,
            slip_text,
            find_bar: find_bar.clone(),
            find_entry: find_entry.clone(),
            find_count,
            status,
        },
        room,
        s: RefCell::new(State::default()),
    });
    web.set_zoom_level(f64::from(ZOOM.get()) / 100.0);
    web.set_background_color(&look::ink("paper"));
    wire_room(&reader, &place);
    let me = Rc::downgrade(&reader);
    reader.w.split.connect_narrow(move || {
        if let Some(me) = me.upgrade().filter(|me| !me.s.borrow().closed) {
            me.s.borrow_mut().peek = false;
            me.sync_chrome();
        }
    });
    dress_lamp(&lamp);
    if welcome {
        reader.go_home();
    } else {
        reader.sync_chrome();
    }

    // Navigation: the page itself, and our own link fragments. Nothing else.
    let me = Rc::downgrade(&reader);
    web.connect_decide_policy(move |web, decision, kind| {
        if kind == PolicyDecisionType::Response {
            return false;
        }
        let action = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(NavigationPolicyDecision::navigation_action);
        let uri = action
            .as_ref()
            .and_then(|action| action.request())
            .and_then(|request| request.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        // What the application loads itself: no gesture, no link, no form...
        let ours = action.as_ref().is_some_and(|a| {
            !a.is_user_gesture() && a.navigation_type() == webkit6::NavigationType::Other
        });
        let page = web.uri().map(|u| u.to_string()).unwrap_or_default();
        let page = page.split('#').next().unwrap_or_default().to_string();
        let (base, fragment) = match uri.split_once('#') {
            Some((base, fragment)) => (base.to_string(), Some(fragment.to_string())),
            None => (uri.clone(), None),
        };
        if kind == PolicyDecisionType::NavigationAction {
            if let Some(id) = fragment.as_deref().and_then(html::link_of_fragment)
                && base == page
            {
                decision.ignore();
                if let Some(me) = me.upgrade()
                    && !me.s.borrow().closed
                    && me.s.borrow().page_uri.as_deref() == Some(base.as_str())
                {
                    me.link(id);
                }
                return true;
            }
            // ...and only the one it is waiting for, once: a page dropped on
            // the view, or any other load WebKit starts by itself, is refused.
            if ours
                && fragment.is_none()
                && let Some(me) = me.upgrade()
                && me.s.borrow_mut().expect.take_if(|e| *e == uri).is_some()
            {
                return false;
            }
        }
        decision.ignore();
        true
    });

    let me = Rc::downgrade(&reader);
    web.connect_load_changed(move |web, event| {
        debug(&format!("load: {event:?}"));
        // Only a document's page has anything to index.
        let document = web.uri().is_some_and(|u| u.starts_with("file:"));
        if event == webkit6::LoadEvent::Finished
            && document
            && let Some(me) = me.upgrade()
            && !me.s.borrow().closed
            && me.s.borrow().page_uri.as_deref() == web.uri().as_deref()
        {
            me.page_ready();
        }
    });

    let me = Rc::downgrade(&reader);
    manager.connect_script_message_received(Some("carrel"), move |_, value| {
        let Some(me) = me.upgrade() else { return };
        if !me.s.borrow().closed {
            me.receive_position(value);
        }
    });

    // The lamp can be turned from any window: every page follows.
    let me = Rc::downgrade(&reader);
    let listener = look::listen(move |lit| {
        let Some(me) = me.upgrade().filter(|me| !me.s.borrow().closed) else {
            return;
        };
        me.w.web.set_background_color(&look::ink("paper"));
        me.js(&format!(
            "document.documentElement.classList.toggle('dark', {lit})"
        ));
        me.room.desk.turn_lamp(lit);
        dress_lamp(&me.w.lamp);
        me.w.window.queue_draw();
    });
    reader.s.borrow_mut().lamp_listener = Some(listener);

    // The right-click menu keeps what works on this page: copying a
    // selection, selecting all. WebKit's Back, Reload and link items would
    // act on the generated page, not on the document.
    web.connect_context_menu(|_, menu, _| {
        for item in menu.items() {
            if !matches!(
                item.stock_action(),
                webkit6::ContextMenuAction::Copy | webkit6::ContextMenuAction::SelectAll
            ) {
                menu.remove(&item);
            }
        }
        // Nothing left (a right-click on a link with nothing selected): no menu.
        menu.n_items() == 0
    });

    let me = Rc::downgrade(&reader);
    web.connect_mouse_target_changed(move |_, hit, _| {
        let Some(me) = me.upgrade() else { return };
        let id = hit.link_uri().and_then(|u| {
            u.split_once('#')
                .and_then(|(_, f)| html::link_of_fragment(f))
        });
        let dest = id.and_then(|id| {
            me.s.borrow()
                .opened
                .as_ref()
                .and_then(|o| reading::link_destination(o, id))
        });
        match dest {
            Some(dest) => me.w.status.set_label(&dest),
            None => me.idle_status(),
        }
    });

    let me = Rc::downgrade(&reader);
    // Enter or a click goes to the section. Moving through the list (arrows,
    // or Tab passing on its way to the page) only moves the focus: a reader
    // tabbing past the outline must not lose their place.
    outline.connect_row_activated(move |_, row| {
        let Some(me) = me.upgrade() else { return };
        let at = usize::try_from(row.index())
            .ok()
            .and_then(|i| me.s.borrow().headings.get(i).map(|h| h.at));
        if let Some(at) = at {
            me.jump(at);
            me.w.web.grab_focus();
        }
    });

    let me = Rc::downgrade(&reader);
    drawer_toggle.connect_clicked(move |t| {
        if let Some(me) = me.upgrade() {
            me.choose_drawer(t.is_active());
        }
    });
    let me = Rc::downgrade(&reader);
    folder_tab.connect_clicked(move |_| {
        if let Some(me) = me.upgrade() {
            me.side(true);
        }
    });
    headings_tab.connect_clicked(move |_| sides.set_visible_child_name("headings"));

    let me = Rc::downgrade(&reader);
    find_entry.connect_search_changed(move |e| {
        if let Some(me) = me.upgrade() {
            me.search(&e.text(), false);
        }
    });
    let me = Rc::downgrade(&reader);
    find_entry.connect_activate(move |_| {
        if let Some(me) = me.upgrade() {
            me.step(true);
        }
    });
    for (signal_forward, button) in [(true, &next), (false, &previous)] {
        let me = Rc::downgrade(&reader);
        button.connect_clicked(move |_| {
            if let Some(me) = me.upgrade() {
                me.step(signal_forward);
            }
        });
    }
    let me = Rc::downgrade(&reader);
    find_entry.connect_next_match(move |_| {
        if let Some(me) = me.upgrade() {
            me.step(true);
        }
    });
    let me = Rc::downgrade(&reader);
    find_entry.connect_previous_match(move |_| {
        if let Some(me) = me.upgrade() {
            me.step(false);
        }
    });
    let keys = gtk::EventControllerKey::new();
    let me = Rc::downgrade(&reader);
    keys.connect_key_pressed(move |_, key, _, mods| {
        if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
            && mods.contains(gdk::ModifierType::SHIFT_MASK)
        {
            if let Some(me) = me.upgrade() {
                me.step(false);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    find_entry.add_controller(keys);
    let me = Rc::downgrade(&reader);
    find_bar.connect_search_mode_enabled_notify(move |bar| {
        let Some(me) = me.upgrade() else { return };
        if bar.is_search_mode() {
            let q = me.w.find_entry.text();
            if !q.is_empty() {
                me.search(&q, false);
            }
        } else {
            me.s.borrow_mut().matches = None;
            me.w.find_count.set_label("");
            me.js("carrel.mark([], null)");
            me.w.web.grab_focus();
        }
    });

    // Drop a file on the window to read it.
    let drop_target = gtk::DropTarget::new(gio::File::static_type(), gdk::DragAction::COPY);
    let me = Rc::downgrade(&reader);
    drop_target.connect_drop(move |_, value, _, _| {
        let (Some(me), Ok(file)) = (me.upgrade(), value.get::<gio::File>()) else {
            return false;
        };
        let Some(path) = file.path() else {
            return false;
        };
        if path.is_dir() {
            me.choose_root(path);
            me.go_home();
        } else {
            me.open(path, Navigation::Choose);
        }
        true
    });
    window.add_controller(drop_target);

    // Actions and their keys.
    let actions: [(&str, &[&str]); 17] = [
        ("open", &["<Control>o"]),
        ("find", &["<Control>f"]),
        ("back", &["<Alt>Left"]),
        ("sidebar", &["F9"]),
        ("reload", &["<Control>r", "F5"]),
        ("close", &["<Control>w", "<Control>q"]),
        ("find-next", &["F3"]),
        ("desk", &["<Alt>Home"]),
        ("folder", &["<Control><Shift>o"]),
        ("filter", &["<Control>p"]),
        ("lamp", &["<Control>l"]),
        (
            "larger",
            &["<Control>plus", "<Control>equal", "<Control>KP_Add"],
        ),
        ("smaller", &["<Control>minus", "<Control>KP_Subtract"]),
        ("usual-size", &["<Control>0"]),
        ("sidebar-closed", &[]),
        ("sidebar-open", &[]),
        ("keys", &["F1", "<Control>question"]),
    ];
    for (name, accels) in actions {
        let action = gio::SimpleAction::new(name, None);
        let me = Rc::downgrade(&reader);
        action.connect_activate(move |_, _| {
            let Some(me) = me.upgrade() else { return };
            match name {
                "open" => choose_file(&me),
                "find" if me.s.borrow().home => me.filter(),
                "find" => {
                    me.w.find_bar.set_search_mode(true);
                    me.w.find_entry.grab_focus();
                }
                "find-next" => me.step(true),
                "back" => me.back(),
                "sidebar" => me.choose_drawer(!me.w.split.is_shown()),
                "sidebar-closed" => me.choose_drawer(false),
                "sidebar-open" => me.choose_drawer(true),
                "keys" => show_keys(&me.w.window),
                "desk" => me.go_home(),
                "folder" => choose_folder(&me),
                "filter" => me.filter(),
                "lamp" => me.turn_lamp(me.w.lamp.upcast_ref()),
                "larger" => me.zoom(1),
                "smaller" => me.zoom(-1),
                "usual-size" => me.zoom(0),
                "reload" => me.reload(true),
                _ => me.w.window.close(),
            }
        });
        window.add_action(&action);
        app.set_accels_for_action(&format!("win.{name}"), accels);
    }
    reader.sync_back(!welcome);
    // `/` finds, as in the terminal reader — but only from the page. As a
    // window shortcut it took the key from the find box itself, so `a/b`
    // could not be typed there.
    let slash = gtk::EventControllerKey::new();
    slash.set_propagation_phase(gtk::PropagationPhase::Capture);
    let win = window.downgrade();
    slash.connect_key_pressed(move |_, key, _, mods| {
        let plain = !mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK,
        );
        if key == gdk::Key::slash
            && plain
            && let Some(win) = win.upgrade()
        {
            let _ = WidgetExt::activate_action(&win, "win.find", None);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    web.add_controller(slash);

    desk_button.set_action_name(Some("win.desk"));
    lamp.set_action_name(Some("win.lamp"));
    back.set_action_name(Some("win.back"));
    find_button.set_action_name(Some("win.find"));

    // The window owns its reader: this handler holds the one strong
    // reference, and every other handler a weak one, so the reader lives
    // exactly as long as the window does.
    let keep = Rc::new(RefCell::new(Some(Rc::clone(&reader))));
    window.connect_close_request(move |_| {
        let closing = keep.borrow().clone();
        if let Some(reader) = closing {
            if reader.s.borrow().closed {
                return glib::Propagation::Stop;
            }
            let mut s = reader.s.borrow_mut();
            s.closed = true;
            let cancel = s.cancel.clone();
            if let Some(monitor) = s.monitor.take() {
                monitor.cancel();
            }
            if let Some(id) = s.reload.take() {
                id.remove();
            }
            if let Some(id) = s.note.take() {
                id.remove();
            }
            if let Some(id) = s.lamp_listener.take() {
                look::forget(id);
            }
            drop(s);
            cancel.cancel();
            reader.room.close();
            reader.w.web.stop_loading();
            // At home the document was already saved, and its hidden page
            // says nothing.
            if reader.s.borrow().mapped && !reader.s.borrow().home {
                // Capture a scroll whose debounced page report has yet to fire.
                // A stalled web process must still allow the window to close.
                reader.w.window.set_sensitive(false);
                let sample = gio::Cancellable::new();
                let timeout = sample.clone();
                let deadline =
                    glib::timeout_add_local_once(Duration::from_millis(500), move || {
                        timeout.cancel()
                    });
                let web = reader.w.web.clone();
                let request = sample.clone();
                let keep = keep.clone();
                web.evaluate_javascript(
                    "carrel.position()",
                    Some(WORLD),
                    None,
                    Some(&sample),
                    move |result| {
                        if !request.is_cancelled() {
                            deadline.remove();
                        }
                        match result {
                            Ok(value) => reader.receive_position(&value),
                            Err(e) => debug(&format!("Final viewport unavailable: {e}")),
                        }
                        positions::Writer::flush(&reader.writer, &reader.w.window);
                        keep.borrow_mut().take();
                        reader.w.window.close();
                    },
                );
                return glib::Propagation::Stop;
            }
            positions::Writer::flush(&reader.writer, &reader.w.window);
            keep.borrow_mut().take();
        }
        glib::Propagation::Proceed
    });
    window.present();
    reader
}

/// The text-size menu.
fn size_menu() -> gtk::MenuButton {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for (words, tip, action) in [
        ("A−", "Smaller text (Ctrl+−)", "win.smaller"),
        ("Usual size", "Usual text size (Ctrl+0)", "win.usual-size"),
        ("A+", "Larger text (Ctrl++)", "win.larger"),
    ] {
        let b = gtk::Button::with_label(words);
        b.set_tooltip_text(Some(tip));
        b.set_action_name(Some(action));
        row.append(&b);
    }
    let button = gtk::MenuButton::new();
    button.set_label("Aa");
    button.set_tooltip_text(Some("Text size"));
    button.set_popover(Some(&gtk::Popover::builder().child(&row).build()));
    button
}

fn dress_lamp(lamp: &gtk::Button) {
    if look::is_lit() {
        lamp.add_css_class("lit");
    } else {
        lamp.remove_css_class("lit");
    }
    print::name_lamp(lamp, look::is_lit());
}

/// Connect the home page, the tree and the folder's name to the window.
fn wire_room(reader: &Rc<Reader>, place: &gtk::MenuButton) {
    let me = Rc::downgrade(reader);
    reader.room.tree.connect_open(move |path, from| {
        if let Some(me) = me.upgrade() {
            me.open_from(path.to_path_buf(), from);
        }
    });
    let me = Rc::downgrade(reader);
    reader.room.desk.connect_asked(move |ask| {
        let Some(me) = me.upgrade() else { return };
        match ask {
            desk::Ask::Open(path, from) => me.open_from(path, &from),
            desk::Ask::ChooseFolder => choose_folder(&me),
            desk::Ask::ChooseFile => choose_file(&me),
            desk::Ask::Folder(path) => me.choose_root(path),
            desk::Ask::Reveal(folder) => {
                me.choose_drawer(true);
                me.side(true);
                me.room.tree.reveal(folder);
            }
            desk::Ask::Lamp => me.turn_lamp(me.w.lamp.upcast_ref()),
        }
    });

    // The folder's name heads the drawer, and opens the list of others.
    let name = gtk::Label::new(None);
    name.add_css_class("name");
    name.set_xalign(0.0);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let path = gtk::Label::new(None);
    path.add_css_class("small");
    path.set_xalign(0.0);
    path.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.append(&name);
    words.append(&path);
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    face.append(&words);
    face.append(&gtk::Image::from_icon_name("carrel-down-symbolic"));
    place.set_child(Some(&face));
    place.set_tooltip_text(Some("Open another folder"));
    let menu = gtk::Popover::new();
    menu.set_has_arrow(false);
    place.set_popover(Some(&menu));
    let me = Rc::downgrade(reader);
    menu.connect_show(move |menu| {
        let Some(me) = me.upgrade() else { return };
        menu.set_child(Some(&place_menu(&me, menu)));
    });
    let said = move |root: Option<&Path>| {
        name.set_label(&root.map_or_else(|| "No folder yet".into(), library::place_name));
        path.set_label(&root.map_or_else(
            || "Open one to see its documents".into(),
            library::place_path,
        ));
    };
    said(None);
    reader.room.connect_root(said);
}

/// The folders read in before, and the way to another.
fn place_menu(reader: &Rc<Reader>, menu: &gtk::Popover) -> gtk::Box {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let here = reader.room.root();
    for p in reader
        .room
        .places()
        .into_iter()
        .filter(|p| Some(p) != here.as_ref())
    {
        let label = gtk::Label::new(Some(&library::place_path(&p)));
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        label.set_max_width_chars(40);
        let b = gtk::Button::builder().child(&label).build();
        let (me, menu) = (Rc::downgrade(reader), menu.downgrade());
        b.connect_clicked(move |_| {
            if let Some(menu) = menu.upgrade() {
                menu.popdown();
            }
            if let Some(me) = me.upgrade() {
                me.choose_root(p.clone());
            }
        });
        list.append(&b);
    }
    for b in entries(menu, &[("Open a folder…", "win.folder")]) {
        list.append(&b);
    }
    list
}

/// Lines of a menu: what each says, and the action it runs.
fn entries(menu: &gtk::Popover, all: &[(&str, &'static str)]) -> Vec<gtk::Button> {
    let entry = |&(words, action): &(&str, &'static str)| {
        let label = gtk::Label::new(Some(words));
        label.set_xalign(0.0);
        let b = gtk::Button::builder().child(&label).build();
        let menu = menu.downgrade();
        b.connect_clicked(move |b| {
            if let Some(menu) = menu.upgrade() {
                menu.popdown();
            }
            let _ = b.activate_action(action, None);
        });
        b
    };
    all.iter().map(entry).collect()
}

/// The button that opens things, and says which keys there are.
fn open_menu() -> gtk::MenuButton {
    let menu = gtk::Popover::new();
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    for b in entries(
        &menu,
        &[
            ("A document…", "win.open"),
            ("A folder…", "win.folder"),
            ("Keyboard shortcuts", "win.keys"),
        ],
    ) {
        list.append(&b);
    }
    menu.set_child(Some(&list));
    let button = gtk::MenuButton::new();
    button.set_label("Open");
    button.set_tooltip_text(Some("Open a document or a folder"));
    button.set_popover(Some(&menu));
    button
}

/// The keys, and what they do. The README lists the same.
const KEYS: &[(&str, &str)] = &[
    ("Ctrl+P", "Find a document in the folder"),
    ("Ctrl+F", "Find words in the document"),
    ("Alt+Left", "Back"),
    ("Alt+Home", "Home"),
    ("F9", "Show or hide the sidebar"),
    ("Ctrl+L", "Light or dark"),
    ("Ctrl++   Ctrl+−   Ctrl+0", "Larger, smaller, usual text"),
    ("Ctrl+O", "Open a document"),
    ("Ctrl+Shift+O", "Open a folder"),
    ("Ctrl+R", "Load the document again"),
    ("Ctrl+W", "Close the window"),
];

fn show_keys(over: &gtk::ApplicationWindow) {
    let grid = gtk::Grid::builder()
        .column_spacing(28)
        .row_spacing(9)
        .build();
    grid.add_css_class("keys");
    for (i, (key, does)) in (0i32..).zip(KEYS) {
        for (column, words) in [(0, key), (1, does)] {
            let l = gtk::Label::new(Some(words));
            l.set_xalign(0.0);
            if column == 0 {
                l.add_css_class("key");
            }
            grid.attach(&l, column, i, 1, 1);
        }
    }
    let w = gtk::Window::builder()
        .transient_for(over)
        .modal(true)
        .destroy_with_parent(true)
        .resizable(false)
        .title("Keyboard shortcuts")
        .child(&grid)
        .build();
    w.add_css_class("carrel");
    let esc = gtk::EventControllerKey::new();
    let me = w.downgrade();
    esc.connect_key_pressed(move |_, key, _, _| match me.upgrade() {
        Some(w) if key == gdk::Key::Escape => {
            w.close();
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
    w.add_controller(esc);
    w.present();
}

fn choose_folder(reader: &Rc<Reader>) {
    let dialog = gtk::FileDialog::builder()
        .title("Open a folder")
        .accept_label("Open this folder")
        .build();
    if let Some(root) = reader.room.root().filter(|r| r.is_dir()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(root)));
    }
    let me = Rc::downgrade(reader);
    dialog.select_folder(
        Some(&reader.w.window),
        gio::Cancellable::NONE,
        move |result| {
            let Some(me) = me.upgrade().filter(|me| !me.s.borrow().closed) else {
                return;
            };
            match result.map(|f| f.path()) {
                Ok(Some(path)) => me.choose_root(path),
                Ok(None) => me.note("Choose a folder on this computer."),
                Err(e)
                    if e.matches(gtk::DialogError::Dismissed)
                        || e.matches(gtk::DialogError::Cancelled) => {}
                Err(e) => me.note(&format!(
                    "Could not show the folder chooser ({e}). Drop a folder on the window instead."
                )),
            }
        },
    );
}

fn choose_file(reader: &Rc<Reader>) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Markdown and text"));
    for pattern in [
        "*.md",
        "*.markdown",
        "*.mdown",
        "*.mkd",
        "*.txt",
        "*.diff",
        "*.patch",
    ] {
        filter.add_pattern(pattern);
    }
    filter.add_mime_type("text/markdown");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    filters.append(&all);
    let (id, cancel) = reader.begin_request();
    let me = Rc::downgrade(reader);
    gtk::FileDialog::builder()
        .title("Open a Markdown file")
        .filters(&filters)
        .default_filter(&filter)
        .build()
        .open(Some(&reader.w.window), Some(&cancel), move |result| {
            let Some(me) = me.upgrade().filter(|me| me.finish_request(id)) else { return };
            me.idle_status();
            match result {
            Ok(file) => match file.path() {
                Some(path) => {
                    me.open(path, Navigation::Choose);
                }
                None => me.note("Choose a file on this computer."),
            },
            Err(e) if e.matches(gtk::DialogError::Dismissed) || e.matches(gtk::DialogError::Cancelled) => {}
            Err(e) => me.note(&format!("Could not show the file chooser ({e}). Open a file from the command line instead.")),
        }});
}

fn main() -> glib::ExitCode {
    look::unpack();
    let app = gtk::Application::builder()
        .application_id("org.carrel.Reader")
        .flags(gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let writer = Rc::new(RefCell::new(positions::Writer::default()));
    let shared = Rc::clone(&writer);
    app.connect_startup(|_| {
        motion::follow_desktop();
        let saved = |name| {
            carrel_state::config::config_dir()
                .and_then(|d| carrel_state::config::load_gtk_in(&d, name))
        };
        look::start(match saved("lamp").as_deref() {
            Some("on") => Some(true),
            Some("off") => Some(false),
            _ => None,
        });
        if let Some(size) = saved("zoom").and_then(|z| z.parse::<i32>().ok()) {
            ZOOM.set(size.clamp(60, 250));
        }
    });
    app.connect_activate(move |app| {
        build(app, true, Rc::clone(&shared));
    });
    app.connect_open(move |app, files, _| {
        for file in files {
            let reader = build(app, false, Rc::clone(&writer));
            match file.path() {
                Some(path) if path.is_dir() => {
                    reader.room.enter(Some(path));
                    reader.go_home();
                }
                Some(path) => reader.open(path, Navigation::Choose),
                None => reader.note("Carrel reads files on this computer only."),
            }
        }
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_in_a_repository_reads_within_the_whole_work_tree() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        let canon = repo.canonicalize().unwrap();
        assert_eq!(folder_of(&repo.join("docs/guide.md")), canon);
        let loose = d.path().join("loose");
        std::fs::create_dir_all(&loose).unwrap();
        assert_eq!(
            folder_of(&loose.join("a.md")),
            loose.canonicalize().unwrap()
        );
    }

    #[test]
    fn past_the_paint_limit_only_the_current_hit_is_painted() {
        let src = "a ".repeat(MAX_PAINTED + 1);
        let o = reading::open(Path::new("/x/d.md"), &src, Path::new("/x"));
        let mut m = carrel_core::search(&o.doc, "a", true);
        m.current = Some(3);
        assert_eq!(mark_script(&o, &m, true), "carrel.mark([], [0,6,0,7])");
    }

    #[test]
    fn a_loose_file_in_the_home_folder_does_not_open_the_whole_home_folder() {
        let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
        let file = home.join("carrel-gtk-test-does-not-exist.md");
        assert_ne!(folder_of(&file), home.canonicalize().unwrap_or(home));
    }

    #[test]
    fn the_mark_call_lists_every_mapped_hit_and_the_current_one() {
        let o = reading::open(Path::new("/x/d.md"), "one two one", Path::new("/x"));
        let mut m = carrel_core::search(&o.doc, "one", true);
        m.current = Some(1);
        assert_eq!(
            mark_script(&o, &m, true),
            "carrel.mark([[0,0,0,3],[0,8,0,11]], [0,8,0,11])"
        );
        assert_eq!(mark_script(&o, &m, false), "carrel.mark([], null)");
    }
}
