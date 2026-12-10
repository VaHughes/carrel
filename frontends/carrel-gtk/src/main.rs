//! The desktop reader: a GTK window around a passive WebKit page.
//!
//! The page is built by `carrel-core`'s HTML emitter and runs no script of
//! its own. Search, links, the outline and reading positions are decided in
//! Rust (`reading.rs`); the one script the application injects
//! (`controller.js`, in an isolated world) only paints highlights, scrolls,
//! and reports what is at the top of the view.

mod positions;
mod reading;

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use carrel_core::{DocByte, Matches, html};
use gtk4::{self as gtk, gdk, gio, glib, prelude::*};
use reading::{Heading, LinkAction, Opened};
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

struct Widgets {
    window: gtk::ApplicationWindow,
    web: WebView,
    outline: gtk::ListBox,
    outline_toggle: gtk::ToggleButton,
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
    theme_handler: Option<(gtk::Settings, glib::SignalHandlerId)>,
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
    /// The outline was shown or hidden by hand; stop choosing for the reader.
    outline_chosen: bool,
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
    s: RefCell<State>,
}

impl Reader {
    /// Show `text` on the status line for a few seconds.
    fn note(self: &Rc<Self>, text: &str) {
        if self.s.borrow().closed {
            return;
        }
        self.w.status.set_label(text);
        if let Some(id) = self.s.borrow_mut().note.take() {
            id.remove();
        }
        let me = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_secs(5), move || {
            if let Some(me) = me.upgrade() {
                me.s.borrow_mut().note = None;
                me.idle_status();
            }
        });
        self.s.borrow_mut().note = Some(id);
    }

    /// The status line when nothing else is being said: how far, and how
    /// long is left.
    fn idle_status(&self) {
        let s = self.s.borrow();
        if s.note.is_some() || s.opening {
            return;
        }
        let Some(o) = s.opened.as_ref() else {
            self.w.status.set_label("");
            return;
        };
        self.w
            .status
            .set_label(&reading::progress(o.words, s.permille));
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
        if let Some(id) = self.s.borrow_mut().note.take() {
            id.remove();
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
                Ok(Ok((opened, root, land, intent))) => me.show(opened, root, land, intent),
                Ok(Err(e)) => me.failed(&reading::cannot_open(&path, &e)),
                Err(_) => me.failed("Opening the document failed."),
            }
        });
    }

    fn show(self: &Rc<Self>, opened: Opened, root: PathBuf, mut land: u32, intent: Navigation) {
        positions::Writer::flush(&self.writer, &self.w.window);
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
            if matches!(intent, Navigation::Choose | Navigation::Follow(_))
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
        self.watch();
        let s = self.s.borrow();
        let o = s.opened.as_ref().expect("just set");
        let name = o.path.file_name().map_or_else(
            || reading::shown(&o.path),
            |n| n.to_string_lossy().into_owned(),
        );
        self.w.window.set_title(Some(&format!("{name} — Carrel")));
        self.sync_back(!s.history.is_empty());
        let base = format!("{}?carrel-page={}", reading::file_uri(&o.path), s.page_id);
        let html = reading::document_html(o, is_dark(&self.w.web));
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
    /// before, show the welcome page rather than an empty gray window.
    fn failed(self: &Rc<Self>, why: &str) {
        debug(why);
        self.note(why);
        if self.s.borrow().opened.is_none() {
            self.load(&reading::welcome_html(is_dark(&self.w.web)), None);
        }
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
        if value
            .object_get_property("kind")
            .map(|k| k.to_str().to_string())
            .as_deref()
            != Some("top")
        {
            return;
        }
        if value.object_get_property("pageId").map(|v| v.to_double())
            != Some(f64::from(self.s.borrow().page_id))
        {
            return;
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

    fn fill_outline(&self) {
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
                label.add_css_class("heading");
            }
            self.w.outline.append(&label);
        }
        if !s.outline_chosen {
            let show = s.headings.len() >= 2;
            drop(s);
            self.w.outline_toggle.set_active(show);
            // The toggle's handler marks every change as the reader's own
            // choice; this one was not.
            self.s.borrow_mut().outline_chosen = false;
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
        if let Some((path, at, root)) = entry {
            self.open(path, Navigation::Back { at, root });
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
        if self.s.borrow().opening && !asked {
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

/// Whether the window is drawn dark: its own text color is light. This is
/// the one answer every theme gives the same way, whether dark came from the
/// theme's name, the dark-preference setting or the desktop's color scheme.
fn is_dark(widget: &impl IsA<gtk::Widget>) -> bool {
    let c = widget.as_ref().color();
    0.2126 * c.red() + 0.7152 * c.green() + 0.0722 * c.blue() > 0.5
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
        .default_width(980)
        .default_height(760)
        .build();

    let open_button = gtk::Button::with_mnemonic("_Open…");
    open_button.set_tooltip_text(Some("Open a Markdown file (Ctrl+O)"));
    let back = gtk::Button::with_mnemonic("_Back");
    back.set_tooltip_text(Some("Back to the document you came from (Alt+Left)"));
    let outline_toggle = gtk::ToggleButton::with_mnemonic("Out_line");
    outline_toggle.set_tooltip_text(Some("Show the headings (F9)"));
    let find_button = gtk::Button::with_mnemonic("_Find");
    find_button.set_tooltip_text(Some("Find in this document (Ctrl+F)"));
    let header = gtk::HeaderBar::new();
    header.pack_start(&open_button);
    header.pack_start(&back);
    header.pack_end(&find_button);
    header.pack_end(&outline_toggle);
    window.set_titlebar(Some(&header));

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
    let previous = gtk::Button::with_label("Previous");
    previous.set_tooltip_text(Some("Previous match (Shift+Enter)"));
    let next = gtk::Button::with_label("Next");
    next.set_tooltip_text(Some("Next match (Enter)"));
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
    status.set_margin_start(12);
    status.set_margin_end(12);
    status.set_margin_top(4);
    status.set_margin_bottom(4);
    status.add_css_class("dim-label");

    let outline = gtk::ListBox::new();
    outline.set_selection_mode(gtk::SelectionMode::Single);
    outline.add_css_class("navigation-sidebar");
    let outline_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&outline)
        .width_request(200)
        .build();
    outline_scroll.set_visible(false);

    let reading_column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    reading_column.append(&find_bar);
    reading_column.append(&web);
    reading_column.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    reading_column.append(&status);

    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_start_child(Some(&outline_scroll));
    paned.set_end_child(Some(&reading_column));
    paned.set_resize_start_child(false);
    paned.set_shrink_start_child(false);
    paned.set_position(250);
    window.set_child(Some(&paned));

    let reader = Rc::new(Reader {
        writer,
        w: Widgets {
            window: window.clone(),
            web: web.clone(),
            outline: outline.clone(),
            outline_toggle: outline_toggle.clone(),
            find_bar: find_bar.clone(),
            find_entry: find_entry.clone(),
            find_count,
            status,
        },
        s: RefCell::new(State::default()),
    });
    if welcome {
        reader.load(&reading::welcome_html(is_dark(&web)), None);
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
        // Only a document's page: the welcome page has nothing to index.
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

    // The theme can change while a page is open: follow it without a
    // reload. Any settings change re-asks, since which one carries the
    // color scheme differs between GTK versions; an idle lets the new
    // style reach the widget before its color is read.
    if let Some(settings) = gtk::Settings::default() {
        let me = Rc::downgrade(&reader);
        let handler = settings.connect_notify_local(None, move |_, _| {
            let me = me.clone();
            glib::idle_add_local_once(move || {
                let Some(me) = me.upgrade() else { return };
                if me.s.borrow().closed {
                    return;
                }
                let dark = is_dark(&me.w.web);
                me.js(&format!(
                    "document.documentElement.classList.toggle('dark', {dark})"
                ));
            });
        });
        reader.s.borrow_mut().theme_handler = Some((settings, handler));
    }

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

    let scroll = outline_scroll.clone();
    let me = Rc::downgrade(&reader);
    outline_toggle.connect_toggled(move |t| {
        scroll.set_visible(t.is_active());
        if let Some(me) = me.upgrade() {
            me.s.borrow_mut().outline_chosen = true;
        }
    });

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
        me.open(path, Navigation::Choose);
        true
    });
    window.add_controller(drop_target);

    // Actions and their keys.
    let actions: [(&str, &[&str]); 7] = [
        ("open", &["<Control>o"]),
        ("find", &["<Control>f"]),
        ("back", &["<Alt>Left"]),
        ("outline", &["F9"]),
        ("reload", &["<Control>r", "F5"]),
        ("close", &["<Control>w", "<Control>q"]),
        ("find-next", &["F3"]),
    ];
    for (name, accels) in actions {
        let action = gio::SimpleAction::new(name, None);
        let me = Rc::downgrade(&reader);
        action.connect_activate(move |_, _| {
            let Some(me) = me.upgrade() else { return };
            match name {
                "open" => choose_file(&me),
                "find" => {
                    me.w.find_bar.set_search_mode(true);
                    me.w.find_entry.grab_focus();
                }
                "find-next" => me.step(true),
                "back" => me.back(),
                "outline" => {
                    me.w.outline_toggle
                        .set_active(!me.w.outline_toggle.is_active())
                }
                "reload" => me.reload(true),
                _ => me.w.window.close(),
            }
        });
        window.add_action(&action);
        app.set_accels_for_action(&format!("win.{name}"), accels);
    }
    reader.sync_back(false);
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

    open_button.set_action_name(Some("win.open"));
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
            if let Some((settings, id)) = s.theme_handler.take() {
                settings.disconnect(id);
            }
            drop(s);
            cancel.cancel();
            reader.w.web.stop_loading();
            if reader.s.borrow().mapped {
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
    let app = gtk::Application::builder()
        .application_id("org.carrel.Reader")
        .flags(gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let writer = Rc::new(RefCell::new(positions::Writer::default()));
    let shared = Rc::clone(&writer);
    app.connect_activate(move |app| {
        build(app, true, Rc::clone(&shared));
    });
    app.connect_open(move |app, files, _| {
        for file in files {
            let reader = build(app, false, Rc::clone(&writer));
            match file.path() {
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
