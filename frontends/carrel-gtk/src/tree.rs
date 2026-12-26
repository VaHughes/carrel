//! The drawer's list of a folder: every document in it and below it, each
//! folder's own a step further in, and a box to filter them.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk4::{self as gtk, gdk, gio, glib, prelude::*};

use crate::{
    fold::Fold,
    library::{self, Library, Row},
    motion::{Motion, QUICK},
    print,
};

/// Rows past this many appear and go at once: they are below the fold.
const UNROLLED: usize = 40;
/// The most results a filter lists.
const MOST_HITS: usize = 300;

/// What a row shows. Kept apart from the library, so a row on its way out
/// can still draw after the library is replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    path: PathBuf,
    name: String,
    /// Beside the name: a folder's count, or where a found document is.
    note: String,
    depth: usize,
    folder: bool,
    open: bool,
}

struct Item {
    line: RefCell<Line>,
    /// How much of the row's height shows while a folder opens or closes.
    share: Cell<f64>,
    widget: glib::WeakRef<Fold>,
}

/// A folder opening or closing: the first rows under it, unrolling.
struct Unroll {
    items: Vec<glib::BoxedAnyObject>,
    motion: Rc<Motion>,
    /// Rows to take away when it ends, for a folder closing.
    closing: bool,
}

type Open = dyn Fn(&Path, &gtk::Widget);

pub struct Tree {
    pub root: gtk::Box,
    pub filter: gtk::SearchEntry,
    list: gtk::ListView,
    model: gio::ListStore,
    empty: gtk::Label,
    /// The filter and the fold-all button.
    bar: gtk::Box,
    folds: gtk::Button,
    /// The first walk of the folder is taking a while.
    busy: Cell<bool>,
    library: RefCell<Option<Rc<Library>>>,
    /// The folder last shown.
    shown: RefCell<Option<PathBuf>>,
    open: RefCell<HashSet<PathBuf>>,
    current: RefCell<Option<PathBuf>>,
    read: RefCell<HashMap<PathBuf, u16>>,
    flash: RefCell<Option<PathBuf>>,
    unroll: RefCell<Option<Unroll>>,
    on_open: RefCell<Option<Rc<Open>>>,
}

fn item_of(object: &glib::Object) -> Option<glib::BoxedAnyObject> {
    object.clone().downcast().ok()
}

fn boxed(line: Line, share: f64) -> glib::BoxedAnyObject {
    glib::BoxedAnyObject::new(Item {
        line: RefCell::new(line),
        share: Cell::new(share),
        widget: glib::WeakRef::new(),
    })
}

impl Tree {
    #[must_use]
    pub fn new() -> Rc<Self> {
        let filter = gtk::SearchEntry::new();
        filter.set_placeholder_text(Some("Find a document"));
        filter.set_hexpand(true);
        filter.set_tooltip_text(Some(
            "Find a document in this folder by its name or path (Ctrl+P)",
        ));
        let folds = gtk::Button::from_icon_name("carrel-folds-symbolic");
        folds.add_css_class("quiet");
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        bar.add_css_class("tree-bar");
        bar.set_visible(false);
        bar.append(&filter);
        bar.append(&folds);

        let model = gio::ListStore::new::<glib::BoxedAnyObject>();
        let list = gtk::ListView::new(
            Some(gtk::NoSelection::new(Some(model.clone()))),
            None::<gtk::ListItemFactory>,
        );
        list.set_single_click_activate(true);
        list.add_css_class("tree");
        // Tab goes past the list, and the arrows move in it. By name, as it
        // is GTK 4.12 and this builds against 4.10; without it, Tab stops at
        // every row.
        if let Some(p) = list.find_property("tab-behavior")
            && let Some(item) =
                glib::EnumClass::with_type(p.value_type()).and_then(|c| c.to_value_by_nick("item"))
        {
            list.set_property_from_value("tab-behavior", &item);
        }
        list.update_property(&[gtk::accessible::Property::Label("Documents in this folder")]);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let empty = gtk::Label::new(None);
        empty.add_css_class("tree-empty");
        empty.set_wrap(true);
        empty.set_justify(gtk::Justification::Center);
        empty.set_visible(false);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&bar);
        root.append(&empty);
        root.append(&scroll);

        let me = Rc::new(Self {
            root,
            filter: filter.clone(),
            list: list.clone(),
            model,
            empty,
            bar: bar.clone(),
            folds: folds.clone(),
            busy: Cell::new(false),
            library: RefCell::default(),
            shown: RefCell::default(),
            open: RefCell::default(),
            current: RefCell::default(),
            read: RefCell::default(),
            flash: RefCell::default(),
            unroll: RefCell::default(),
            on_open: RefCell::default(),
        });
        me.make_rows();

        let tree = Rc::downgrade(&me);
        list.connect_activate(move |_, at| {
            if let Some(me) = tree.upgrade() {
                me.activate(at);
            }
        });
        let tree = Rc::downgrade(&me);
        filter.connect_search_changed(move |_| {
            if let Some(me) = tree.upgrade() {
                me.refill();
            }
        });
        // Enter in the box opens the best match.
        let tree = Rc::downgrade(&me);
        filter.connect_activate(move |f| {
            if let Some(me) = tree.upgrade()
                && !f.text().trim().is_empty()
            {
                // The box waits for a pause in typing before it filters, and
                // Enter does not wait.
                me.refill();
                me.activate(0);
            }
        });
        let tree = Rc::downgrade(&me);
        filter.connect_stop_search(move |f| {
            f.set_text("");
            if let Some(me) = tree.upgrade() {
                me.refill();
            }
        });
        let keys = gtk::EventControllerKey::new();
        let tree = Rc::downgrade(&me);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Down
                && let Some(me) = tree.upgrade()
            {
                me.list.child_focus(gtk::DirectionType::TabForward);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        filter.add_controller(keys);
        let tree = Rc::downgrade(&me);
        folds.connect_clicked(move |_| {
            if let Some(me) = tree.upgrade() {
                me.fold_all();
            }
        });
        let keys = gtk::EventControllerKey::new();
        let tree = Rc::downgrade(&me);
        keys.connect_key_pressed(move |_, key, _, _| {
            tree.upgrade()
                .map_or(glib::Propagation::Proceed, |me| me.key(key))
        });
        list.add_controller(keys);
        me
    }

    /// `f` is told the document chosen and the row it was chosen from.
    pub fn connect_open(&self, f: impl Fn(&Path, &gtk::Widget) + 'static) {
        self.on_open.replace(Some(Rc::new(f)));
    }

    fn make_rows(self: &Rc<Self>) {
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, li| {
            let Some(li) = li.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let guides = gtk::DrawingArea::new();
            let chevron = gtk::Image::from_icon_name("carrel-chevron-symbolic");
            chevron.add_css_class("chevron");
            let icon = gtk::Image::new();
            icon.add_css_class("kind");
            let name = gtk::Label::new(None);
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            name.add_css_class("name");
            let note = gtk::Label::new(None);
            note.set_xalign(1.0);
            note.set_hexpand(true);
            note.set_ellipsize(gtk::pango::EllipsizeMode::Start);
            note.add_css_class("note");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("row");
            row.append(&guides);
            row.append(&chevron);
            row.append(&icon);
            row.append(&name);
            row.append(&note);
            li.set_child(Some(&Fold::new(&row)));
        });
        let tree = Rc::downgrade(self);
        factory.connect_bind(move |_, li| {
            let Some(li) = li.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let (Some(me), Some(fold), Some(object)) = (
                tree.upgrade(),
                li.child().and_downcast::<Fold>(),
                li.item().as_ref().and_then(item_of),
            ) else {
                return;
            };
            let item = object.borrow::<Item>();
            item.widget.set(Some(&fold));
            fold.set_share(item.share.get());
            fold.set_item(Some(object.clone()));
            me.dress_row(&fold, &item.line.borrow());
        });
        factory.connect_unbind(|_, li| {
            let Some(li) = li.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            if let Some(fold) = li.child().and_downcast::<Fold>() {
                if let Some(object) = fold.item() {
                    object.borrow::<Item>().widget.set(None);
                }
                fold.set_item(None);
            }
        });
        self.list.set_factory(Some(&factory));
    }

    fn dress_row(&self, fold: &Fold, line: &Line) {
        let Some(row) = fold.first_child() else {
            return;
        };
        let parts: Vec<gtk::Widget> =
            std::iter::successors(row.first_child(), WidgetExt::next_sibling).collect();
        let [guides, chevron, icon, name, note] = parts.as_slice() else {
            return;
        };
        let depth = i32::try_from(line.depth.min(24)).unwrap_or(24);
        // The guides are as wide as they are deep, so the width says how
        // many there are.
        if let Some(g) = guides.downcast_ref::<gtk::DrawingArea>() {
            g.set_content_width(depth * print::STEP);
            g.set_draw_func(move |_, cr, _, h| print::draw_guides(cr, depth, h));
        }
        chevron.set_opacity(if line.folder { 1.0 } else { 0.0 });
        set_class(chevron, "open", line.open);
        if let Some(i) = icon.downcast_ref::<gtk::Image>() {
            i.set_icon_name(Some(if line.folder {
                "carrel-folder-symbolic"
            } else {
                "carrel-page-symbolic"
            }));
        }
        if let Some(l) = name.downcast_ref::<gtk::Label>() {
            l.set_label(&line.name);
        }
        let read = self.read.borrow().get(&line.path).copied();
        let far = match read {
            _ if line.folder => None,
            Some(p) if p >= crate::desk::READ => Some("read".to_string()),
            Some(p) if p >= 10 => Some(format!("{}%", p / 10)),
            _ => None,
        };
        let filtered = !line.folder && !line.note.is_empty();
        if let Some(l) = note.downcast_ref::<gtk::Label>() {
            let text = far.as_deref().filter(|_| !filtered).unwrap_or(&line.note);
            l.set_label(text);
            l.set_visible(!text.is_empty());
        }
        set_class(&row, "folder", line.folder);
        set_class(&row, "started", far.is_some() && !filtered);
        set_class(
            &row,
            "current",
            !line.folder && self.current.borrow().as_ref() == Some(&line.path),
        );
        set_class(
            &row,
            "flash",
            self.flash.borrow().as_ref() == Some(&line.path),
        );
        fold.set_tooltip_text(Some(&library::place_path(&line.path)));
        let says = if line.folder {
            format!(
                "{}, folder, {}, {}",
                line.name,
                line.note,
                if line.open { "open" } else { "closed" }
            )
        } else {
            match &far {
                Some(far) => format!("{}, {far}", line.name),
                None => line.name.clone(),
            }
        };
        fold.update_property(&[gtk::accessible::Property::Label(&says)]);
    }

    fn redress(&self) {
        for i in 0..self.model.n_items() {
            let Some(object) = self.model.item(i).as_ref().and_then(item_of) else {
                continue;
            };
            let item = object.borrow::<Item>();
            if let Some(fold) = item.widget.upgrade() {
                self.dress_row(&fold, &item.line.borrow());
            }
        }
    }

    fn line_at(&self, at: u32) -> Option<Line> {
        let object = self.model.item(at).as_ref().and_then(item_of)?;
        let line = object.borrow::<Item>().line.borrow().clone();
        Some(line)
    }

    fn activate(self: &Rc<Self>, at: u32) {
        // A row half unrolled is in the way of the numbering; end it first.
        let path = self.line_at(at).map(|l| l.path);
        self.settle();
        let Some(at) = path.and_then(|p| self.position(&p)) else {
            return;
        };
        let Some(line) = self.line_at(at) else { return };
        if line.folder {
            self.toggle(at, !line.open);
            return;
        }
        let from = self
            .model
            .item(at)
            .as_ref()
            .and_then(item_of)
            .and_then(|o| o.borrow::<Item>().widget.upgrade())
            .map_or_else(|| self.list.clone().upcast(), Cast::upcast::<gtk::Widget>);
        let open = self.on_open.borrow().clone();
        if let Some(open) = open {
            open(&line.path, &from);
        }
    }

    fn position(&self, path: &Path) -> Option<u32> {
        (0..self.model.n_items()).find(|&i| {
            self.model
                .item(i)
                .as_ref()
                .and_then(item_of)
                .is_some_and(|o| o.borrow::<Item>().line.borrow().path == path)
        })
    }

    /// Right opens a folder and Left closes it, or goes up to the folder a
    /// row is in: the way every tree has worked for forty years.
    fn key(self: &Rc<Self>, key: gdk::Key) -> glib::Propagation {
        let focused = self
            .list
            .focus_child()
            .and_then(|c| c.first_child())
            .and_downcast::<Fold>()
            .and_then(|f| f.item());
        let Some(object) = focused else {
            return glib::Propagation::Proceed;
        };
        let line = object.borrow::<Item>().line.borrow().clone();
        let Some(at) = self.position(&line.path) else {
            return glib::Propagation::Proceed;
        };
        match key {
            gdk::Key::Right if line.folder && !line.open => {
                self.settle();
                if let Some(at) = self.position(&line.path) {
                    self.toggle(at, true);
                }
            }
            gdk::Key::Right if line.folder => {
                self.list.child_focus(gtk::DirectionType::Down);
            }
            gdk::Key::Left if line.folder && line.open => {
                self.settle();
                if let Some(at) = self.position(&line.path) {
                    self.toggle(at, false);
                }
            }
            gdk::Key::Left => {
                let up = (0..at)
                    .rev()
                    .find(|&i| self.line_at(i).is_some_and(|l| l.depth < line.depth));
                if let Some(up) = up {
                    self.focus_row(up);
                }
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    /// Scroll to a row and put the keyboard on it.
    fn focus_row(&self, at: u32) {
        // `scroll_to` is GTK 4.12; the action it wraps is older.
        let _ = self
            .list
            .activate_action("list.scroll-to-item", Some(&at.to_variant()));
        let object = self.model.item(at).as_ref().and_then(item_of);
        if let Some(cell) = object
            .and_then(|o| o.borrow::<Item>().widget.upgrade())
            .and_then(|f| f.parent())
        {
            cell.grab_focus();
        }
    }

    fn filtering(&self) -> bool {
        !self.filter.text().trim().is_empty()
    }

    fn line(&self, lib: &Library, row: &Row) -> Line {
        match *row {
            Row::Folder { folder, depth } => {
                let f = &lib.folders[folder];
                Line {
                    path: f.path.clone(),
                    name: f.name.clone(),
                    note: f.total.to_string(),
                    depth,
                    folder: true,
                    open: self.open.borrow().contains(&f.path),
                }
            }
            Row::Doc { doc, depth } => Line {
                path: lib.docs[doc].path.clone(),
                name: lib.docs[doc].name.clone(),
                note: String::new(),
                depth,
                folder: false,
                open: false,
            },
        }
    }

    /// What the list should show now.
    fn lines(&self) -> Vec<Line> {
        let lib = self.library.borrow();
        let Some(lib) = lib.as_ref() else {
            return Vec::new();
        };
        if self.filtering() {
            return lib
                .matching(&self.filter.text(), MOST_HITS)
                .into_iter()
                .map(|i| {
                    let d = &lib.docs[i];
                    let inside = d.rel.strip_suffix(&d.name).unwrap_or("");
                    Line {
                        path: d.path.clone(),
                        name: d.name.clone(),
                        note: inside.trim_end_matches('/').to_string(),
                        depth: 0,
                        folder: false,
                        open: false,
                    }
                })
                .collect();
        }
        lib.rows_under(0, &self.open.borrow())
            .iter()
            .map(|r| self.line(lib, r))
            .collect()
    }

    /// Bring the list to what it should show, replacing only the stretch
    /// that differs, so the view stays where it is.
    fn refill(&self) {
        self.settle();
        let new = self.lines();
        let old: Vec<Line> = (0..self.model.n_items())
            .filter_map(|i| self.line_at(i))
            .collect();
        let (keep, gone, fresh) = library::changed(&old, &new);
        if gone > 0 || !fresh.is_empty() {
            let fresh: Vec<_> = fresh.iter().map(|l| boxed(l.clone(), 1.0)).collect();
            let at = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            self.model.splice(at(keep), at(gone), &fresh);
        }
        let filtering = self.filtering();
        let say = match self.library.borrow().as_ref() {
            Some(lib) if !lib.is_empty() && filtering && new.is_empty() => Some(format!(
                "Nothing here is called “{}”. Esc clears the filter.",
                self.filter.text().trim()
            )),
            None if self.busy.get() => Some("Looking for documents…".into()),
            _ => None,
        };
        self.empty.set_visible(say.is_some());
        self.empty.set_label(say.as_deref().unwrap_or(""));
        let folders = self
            .library
            .borrow()
            .as_ref()
            .is_some_and(|l| l.folders.len() > 1);
        self.folds.set_visible(folders && !filtering);
        self.name_folds();
    }

    /// Say what the fold button will do.
    fn name_folds(&self) {
        let says = if self.open.borrow().is_empty() {
            "Open every folder"
        } else {
            "Close every folder"
        };
        self.folds.set_tooltip_text(Some(says));
        self.folds
            .update_property(&[gtk::accessible::Property::Label(says)]);
    }

    /// Say that the folder is being read, until a library comes.
    pub fn set_busy(&self) {
        self.busy.set(self.library.borrow().is_none());
        self.refill();
    }

    fn fold_all(&self) {
        let all: HashSet<PathBuf> = match self.library.borrow().as_ref() {
            Some(lib) if self.open.borrow().is_empty() => lib.every_folder(),
            _ => HashSet::new(),
        };
        self.open.replace(all);
        self.refill();
    }

    /// End a folder's movement now, as it would have ended.
    fn settle(&self) {
        let Some(unroll) = self.unroll.take() else {
            return;
        };
        unroll.motion.jump(1.0);
        self.finish(&unroll);
    }

    fn finish(&self, unroll: &Unroll) {
        if unroll.closing {
            let first = unroll.items.first().and_then(|o| self.model.find(o));
            if let Some(first) = first {
                let n = u32::try_from(unroll.items.len()).unwrap_or(0);
                self.model.splice(first, n, &[] as &[glib::BoxedAnyObject]);
            }
            return;
        }
        for object in &unroll.items {
            let item = object.borrow::<Item>();
            item.share.set(1.0);
            if let Some(w) = item.widget.upgrade() {
                w.set_share(1.0);
            }
        }
    }

    /// Open or close the folder at row `at`, unrolling what is in it.
    fn toggle(self: &Rc<Self>, at: u32, open: bool) {
        self.settle();
        let Some(object) = self.model.item(at).as_ref().and_then(item_of) else {
            return;
        };
        let item = object.borrow::<Item>();
        let path = item.line.borrow().path.clone();
        item.line.borrow_mut().open = open;
        if open {
            self.open.borrow_mut().insert(path.clone());
        } else {
            self.open.borrow_mut().remove(&path);
        }
        self.name_folds();
        if let Some(w) = item.widget.upgrade() {
            self.dress_row(&w, &item.line.borrow());
        }
        let unrolled: Vec<glib::BoxedAnyObject> = if open {
            let lib = self.library.borrow();
            let Some((lib, folder)) = lib.as_ref().and_then(|l| Some((l, l.folder_at(&path)?)))
            else {
                return;
            };
            let rows = lib.rows_under(folder, &self.open.borrow());
            let new: Vec<_> = rows
                .iter()
                .enumerate()
                .map(|(i, r)| boxed(self.line(lib, r), if i < UNROLLED { 0.0 } else { 1.0 }))
                .collect();
            self.model.splice(at + 1, 0, &new);
            new.into_iter().take(UNROLLED).collect()
        } else {
            let depth = item.line.borrow().depth;
            let under = (at + 1..self.model.n_items())
                .take_while(|&i| self.line_at(i).is_some_and(|l| l.depth > depth))
                .count();
            let keep = under.min(UNROLLED);
            let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            if under > keep {
                self.model.splice(
                    at + 1 + count(keep),
                    count(under - keep),
                    &[] as &[glib::BoxedAnyObject],
                );
            }
            (0..count(keep))
                .filter_map(|i| self.model.item(at + 1 + i).as_ref().and_then(item_of))
                .collect()
        };
        if unrolled.is_empty() {
            return;
        }
        let motion = Motion::new(0.0);
        self.unroll.replace(Some(Unroll {
            items: unrolled.clone(),
            motion: motion.clone(),
            closing: !open,
        }));
        let me = Rc::downgrade(self);
        motion.to(&self.list, 1.0, QUICK, move |t, done| {
            #[allow(clippy::cast_precision_loss)]
            let edge = (if open { t } else { 1.0 - t }) * unrolled.len() as f64;
            for (i, object) in unrolled.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let share = (edge - i as f64).clamp(0.0, 1.0);
                let item = object.borrow::<Item>();
                item.share.set(share);
                if let Some(w) = item.widget.upgrade() {
                    w.set_share(share);
                }
            }
            if done && let Some(me) = me.upgrade() {
                let unroll = me.unroll.take();
                if let Some(unroll) = unroll {
                    me.finish(&unroll);
                }
            }
        });
    }

    /// Show `library`; `None` while there is none to show.
    pub fn set_library(&self, library: Option<Rc<Library>>) {
        // Against the last folder shown, not the last library: a folder that
        // is gone for a moment comes back as it was.
        if let Some(new) = library
            .as_ref()
            .filter(|new| self.shown.borrow().as_ref() != Some(&new.root))
        {
            self.shown.replace(Some(new.root.clone()));
            self.open.replace(new.first_open());
            self.filter.set_text("");
        }
        // Nothing to filter: a folder with nothing in it, or none chosen.
        self.bar
            .set_visible(library.as_ref().is_some_and(|l| !l.is_empty()));
        self.library.replace(library);
        self.busy.set(false);
        self.refill();
    }

    /// How far each document was read, in thousandths.
    pub fn set_read(&self, read: HashMap<PathBuf, u16>) {
        if *self.read.borrow() != read {
            self.read.replace(read);
            self.redress();
        }
    }

    /// Mark the document on screen.
    pub fn set_current(&self, path: Option<&Path>) {
        let new = path.map(Path::to_path_buf);
        if *self.current.borrow() != new {
            self.current.replace(new);
            self.redress();
        }
    }

    /// Open the way to `folder` and light it up.
    pub fn reveal(self: &Rc<Self>, folder: usize) {
        self.settle();
        let lib = self.library.borrow().clone();
        let Some(lib) = lib else { return };
        if !self.filter.text().is_empty() {
            self.filter.set_text("");
        }
        let target = lib.folders.get(folder).map(|f| f.path.clone());
        // The spine for documents in no subfolder is the root, whose documents come last.
        let target = if folder == 0 {
            lib.folders[0]
                .docs
                .first()
                .map(|&d| lib.docs[d].path.clone())
        } else {
            target
        };
        let Some(target) = target else { return };
        self.open.borrow_mut().extend(lib.above(folder));
        self.flash.replace(Some(target.clone()));
        self.refill();
        self.redress();
        if let Some(at) = self.position(&target) {
            if self.line_at(at).is_some_and(|l| l.folder && !l.open) {
                self.toggle(at, true);
            }
            self.focus_row(at);
        }
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
            if let Some(me) = me.upgrade() {
                me.flash.replace(None);
                me.redress();
            }
        });
    }
}

fn set_class(w: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        w.add_css_class(class);
    } else {
        w.remove_css_class(class);
    }
}
