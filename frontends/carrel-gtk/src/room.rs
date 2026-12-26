//! The folder being read in: walking it, following it as it changes, and
//! keeping the tree in the drawer and the home page in step with it.
//!
//! Nothing here touches the disk on the UI thread. A walk runs on a worker
//! and gives up when the folder is changed or the window closes.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use carrel_state::{config, scan, state};
use gtk4::{self as gtk, gio, glib, prelude::*};

use crate::{
    desk::{Desk, Shelf, View},
    library::{self, Doc, Glance, Library, Overview, Visit},
    tree::Tree,
};

/// The soonest a folder is walked again, to notice what changed in it.
const AGAIN: Duration = Duration::from_secs(3);
const MOST_VISITS: usize = 200;

type Told = Rc<dyn Fn(Option<&Path>)>;
type Glances = Arc<Mutex<HashMap<PathBuf, (SystemTime, Glance)>>>;

/// What one walk brought back.
struct Survey {
    shelf: Shelf,
    library: Option<Library>,
    overview: Option<Overview>,
    read: HashMap<PathBuf, u16>,
    past: Past,
    fresh: Vec<(Doc, Glance)>,
    start: Option<(Doc, Glance)>,
}

/// What was read before, wherever it is.
struct Past {
    visits: Vec<Visit>,
    /// The latest of them, with what their cards say.
    cards: Vec<(Visit, Glance)>,
    places: Vec<PathBuf>,
}

pub struct Room {
    pub tree: Rc<Tree>,
    pub desk: Rc<Desk>,
    root: RefCell<Option<PathBuf>>,
    library: RefCell<Option<Rc<Library>>>,
    /// Counts walks asked for; an answer to any but the last is dropped.
    walk: Cell<u64>,
    stop: RefCell<Arc<AtomicBool>>,
    busy: Cell<bool>,
    again: RefCell<Option<glib::SourceId>>,
    glances: Glances,
    /// The folders read in before, those that are still there.
    places: RefCell<Vec<PathBuf>>,
    on_root: RefCell<Option<Told>>,
    closed: Cell<bool>,
}

impl Room {
    #[must_use]
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            tree: Tree::new(),
            desk: Desk::new(),
            root: RefCell::default(),
            library: RefCell::default(),
            walk: Cell::new(0),
            stop: RefCell::default(),
            busy: Cell::new(false),
            again: RefCell::default(),
            glances: Glances::default(),
            places: RefCell::default(),
            on_root: RefCell::default(),
            closed: Cell::new(false),
        })
    }

    /// `f` is told whenever another folder is read in.
    pub fn connect_root(&self, f: impl Fn(Option<&Path>) + 'static) {
        self.on_root.replace(Some(Rc::new(f)));
    }

    #[must_use]
    pub fn root(&self) -> Option<PathBuf> {
        self.root.borrow().clone()
    }

    #[must_use]
    pub fn places(&self) -> Vec<PathBuf> {
        self.places.borrow().clone()
    }

    /// Whether a folder was ever walked here, or is being.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.walk.get() > 0
    }

    /// Read in `root` from now on.
    pub fn enter(self: &Rc<Self>, root: Option<PathBuf>) {
        self.stop.borrow().store(true, Ordering::Relaxed);
        self.root.replace(root.clone());
        self.library.replace(None);
        self.tree.set_library(None);
        let told = self.on_root.borrow().clone();
        if let Some(told) = told {
            told(root.as_deref());
        }
        self.busy.set(false);
        self.look();
        // Said only if the walk is slow enough to be waited for. What was
        // read does not depend on the folder, and does not wait for it.
        let me = Rc::downgrade(self);
        let walk = self.walk.get();
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            let waiting = move |me: &Self| me.busy.get() && me.walk.get() == walk;
            let Some(glances) = me
                .upgrade()
                .filter(|me| waiting(me) && me.root().is_some())
                .map(|me| {
                    me.tree.set_busy();
                    me.glances.clone()
                })
            else {
                return;
            };
            glib::spawn_future_local(async move {
                let past = gio::spawn_blocking(move || past(&glances)).await;
                if let (Ok(past), Some(me)) = (past, me.upgrade().filter(|me| waiting(me))) {
                    me.places.replace(past.places.clone());
                    me.desk.show(View {
                        shelf: Shelf::Looking,
                        root: me.root(),
                        library: None,
                        overview: None,
                        visits: past.cards,
                        fresh: Vec::new(),
                        start: None,
                        places: past.places,
                        now: library::epoch(SystemTime::now()),
                    });
                }
            });
        });
    }

    /// Walk the folder again, unless a walk is under way.
    pub fn look(self: &Rc<Self>) {
        if self.busy.replace(true) || self.closed.get() {
            return;
        }
        if let Some(id) = self.again.take() {
            id.remove();
        }
        let walk = self.walk.get() + 1;
        self.walk.set(walk);
        let stop = Arc::new(AtomicBool::new(false));
        self.stop.replace(stop.clone());
        let root = self.root();
        let glances = self.glances.clone();
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let started = Instant::now();
            let found = gio::spawn_blocking(move || survey(root.as_deref(), &glances, &stop)).await;
            let took = started.elapsed();
            let Some(me) = me.upgrade().filter(|m| m.walk.get() == walk) else {
                return;
            };
            me.busy.set(false);
            if let Ok(Some(found)) = found {
                me.take(found);
            }
            me.schedule(took);
        });
    }

    fn take(self: &Rc<Self>, found: Survey) {
        // The same folder, unchanged: keep the one the tree already holds.
        let same = found.library.as_ref() == self.library.borrow().as_deref();
        if !same {
            let library = found.library.map(Rc::new);
            self.library.replace(library.clone());
            self.tree.set_library(library);
        }
        self.tree.set_read(found.read);
        self.places.replace(found.past.places.clone());
        self.desk.show(View {
            shelf: found.shelf,
            root: self.root(),
            library: self.library.borrow().clone(),
            overview: found.overview,
            visits: found.past.cards,
            fresh: found.fresh,
            start: found.start,
            places: found.past.places,
            now: library::epoch(SystemTime::now()),
        });
    }

    /// Look again in a while: soon in a small folder, later in one that
    /// takes long to walk, and only while someone is looking at the window.
    fn schedule(self: &Rc<Self>, took: Duration) {
        if self.closed.get() {
            return;
        }
        let wait = AGAIN.max(took * 50).min(Duration::from_secs(300));
        let me = Rc::downgrade(self);
        let id = glib::timeout_add_local(wait, move || {
            let Some(me) = me.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let watched = me
                .tree
                .root
                .root()
                .and_downcast::<gtk::Window>()
                .is_some_and(|w| w.is_active())
                && (me.tree.root.is_mapped() || me.desk.root.is_mapped());
            if !watched {
                return glib::ControlFlow::Continue;
            }
            me.again.replace(None);
            me.look();
            glib::ControlFlow::Break
        });
        if let Some(old) = self.again.replace(Some(id)) {
            old.remove();
        }
    }

    pub fn close(&self) {
        self.closed.set(true);
        self.stop.borrow().store(true, Ordering::Relaxed);
        if let Some(id) = self.again.take() {
            id.remove();
        }
    }
}

/// `path`'s title and first words, read again only when it has changed.
fn glance_at(glances: &Glances, path: &Path, modified: SystemTime) -> Glance {
    let known = glances.lock().ok().and_then(|g| g.get(path).cloned());
    if let Some((at, g)) = known
        && at == modified
    {
        return g;
    }
    let g = library::glance(path);
    if let Ok(mut all) = glances.lock() {
        if all.len() > 500 {
            all.clear();
        }
        all.insert(path.to_path_buf(), (modified, g.clone()));
    }
    g
}

fn past(glances: &Glances) -> Past {
    let visits = state::state_dir().map_or_else(Vec::new, |d| library::visits(&d, MOST_VISITS));
    let cards = visits
        .iter()
        .take(5)
        .map(|v| {
            let at = std::fs::metadata(&v.path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (v.clone(), glance_at(glances, &v.path, at))
        })
        .collect();
    let places = config::config_dir()
        .map_or_else(Vec::new, |d| config::load_places_in(&d))
        .into_iter()
        .filter(|p| p.is_dir())
        .collect();
    Past {
        visits,
        cards,
        places,
    }
}

/// Everything the home page and the tree need, gathered on a worker.
/// `None` when told to stop.
fn survey(root: Option<&Path>, glances: &Glances, stop: &AtomicBool) -> Option<Survey> {
    let (shelf, library) = match root {
        None => (Shelf::None, None),
        Some(root) => match std::fs::read_dir(root) {
            Err(e) => (Shelf::Gone(reason(&e)), None),
            Ok(_) => {
                // Saved places are kept under real paths, so a folder reached
                // through a link is walked by its real one.
                let real = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
                let mut found = Vec::new();
                let whole = scan::walk_until(&real, stop, |e| {
                    let bytes = std::fs::metadata(&e.path).map_or(0, |m| m.len());
                    found.push((e.path, e.mtime, bytes));
                    true
                });
                if !whole {
                    return None;
                }
                (Shelf::Ready, Some(Library::new(&real, found)))
            }
        },
    };
    // Read after the walk, which may have been long.
    let past = past(glances);
    let known = |lib: &Library, i: usize| {
        let d = lib.docs[i].clone();
        let g = glance_at(glances, &d.path, d.modified);
        (d, g)
    };
    let fresh = library.as_ref().map_or_else(Vec::new, |lib| {
        lib.newest(6).into_iter().map(|i| known(lib, i)).collect()
    });
    // Only someone who has read nothing yet is told where to begin.
    let start = library
        .as_ref()
        .filter(|_| past.visits.is_empty())
        .and_then(|lib| Some(known(lib, lib.start()?)));
    Some(Survey {
        overview: library.as_ref().map(|l| l.overview(SystemTime::now())),
        read: past
            .visits
            .iter()
            .filter_map(|v| Some((v.path.clone(), v.permille?)))
            .collect(),
        start,
        shelf,
        library,
        fresh,
        past,
    })
}

/// Why a folder would not open, as the end of a sentence.
fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "it isn’t there any more".into(),
        std::io::ErrorKind::PermissionDenied => "you don’t have permission to read it".into(),
        std::io::ErrorKind::NotADirectory => "it is a file, not a folder".into(),
        _ => carrel_state::clip::line(&e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn a_folder_behind_a_link_lists_the_paths_places_are_saved_under() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().canonicalize().unwrap().join("real");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("a.md"), "# A").unwrap();
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let found = survey(Some(&link), &Glances::default(), &AtomicBool::new(false));
        assert_eq!(
            found.unwrap().library.unwrap().docs[0].path,
            real.join("a.md")
        );
    }

    #[test]
    fn a_folder_that_is_gone_or_a_file_says_so() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("a.md");
        std::fs::write(&file, "# A").unwrap();
        let go = AtomicBool::new(false);
        let look = |p: &Path| survey(Some(p), &Glances::default(), &go).unwrap().shelf;
        assert_eq!(
            look(&d.path().join("no")),
            Shelf::Gone("it isn’t there any more".into())
        );
        assert_eq!(
            look(&file),
            Shelf::Gone("it is a file, not a folder".into())
        );
        assert_eq!(look(d.path()), Shelf::Ready);
    }

    #[test]
    fn a_walk_told_to_stop_brings_nothing_back() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.md"), "# A").unwrap();
        assert!(survey(Some(d.path()), &Glances::default(), &AtomicBool::new(true)).is_none());
    }
}
