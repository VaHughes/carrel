//! The home page: what you were reading, what you read lately, what changed,
//! and the folder at a glance, under a desk lamp.

use std::{cell::RefCell, path::Path, path::PathBuf, rc::Rc};

use gtk4::{self as gtk, glib, prelude::*};

use crate::{
    fold::Column,
    library::{self, Doc, Glance, Library, Overview, Visit},
    print::{self, Lamp, Ribbon},
};

/// How the folder on the desk is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shelf {
    /// No folder was ever chosen.
    None,
    /// The first walk of it is under way.
    Looking,
    Ready,
    /// It cannot be read; the reason, as the end of a sentence.
    Gone(String),
}

/// Read this far, in thousandths, a document was read.
pub const READ: u16 = 980;

/// Everything the home page shows.
#[derive(Clone, Debug)]
pub struct View {
    pub shelf: Shelf,
    pub root: Option<PathBuf>,
    pub library: Option<Rc<Library>>,
    pub overview: Option<Overview>,
    pub visits: Vec<(Visit, Glance)>,
    pub fresh: Vec<(Doc, Glance)>,
    /// Where to begin, for someone who has read nothing yet.
    pub start: Option<(Doc, Glance)>,
    pub places: Vec<PathBuf>,
    /// Now, in seconds since the epoch.
    pub now: u64,
}

/// What is asked of the window from the home page.
pub enum Ask {
    /// Open this document; the widget is what was pressed.
    Open(PathBuf, gtk::Widget),
    ChooseFolder,
    ChooseFile,
    /// Read in this folder instead.
    Folder(PathBuf),
    /// Show this folder of the library in the drawer.
    Reveal(usize),
    Lamp,
}

type Asked = Rc<dyn Fn(Ask)>;

pub struct Desk {
    pub root: gtk::ScrolledWindow,
    pub lamp: Lamp,
    switch: gtk::Button,
    greeting: gtk::Label,
    line: gtk::Label,
    /// What there is to do when there is nothing to read.
    call: gtk::Box,
    reading: gtk::Box,
    lately: gtk::Box,
    fresh: gtk::Box,
    glance: gtk::Box,
    folders: gtk::Box,
    /// The big card, which a closing page returns to.
    card: RefCell<Option<gtk::Widget>>,
    last: RefCell<Option<View>>,
    asked: RefCell<Option<Asked>>,
}

impl Desk {
    #[must_use]
    pub fn new() -> Rc<Self> {
        let greeting = gtk::Label::new(None);
        greeting.add_css_class("greeting");
        greeting.set_xalign(0.0);
        greeting.set_wrap(true);
        let line = gtk::Label::new(None);
        line.add_css_class("standfirst");
        line.set_xalign(0.0);
        line.set_wrap(true);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 6);
        words.set_hexpand(true);
        words.set_valign(gtk::Align::End);
        words.append(&greeting);
        words.append(&line);
        let lamp = Lamp::new();
        let switch = gtk::Button::builder().child(&lamp.area).build();
        switch.add_css_class("lamp");
        switch.set_valign(gtk::Align::End);
        print::name_lamp(&switch, crate::look::is_lit());
        let mast = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        mast.add_css_class("mast");
        mast.append(&words);
        mast.append(&switch);

        let section = |class: &str| {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.add_css_class("section");
            b.add_css_class(class);
            b.set_visible(false);
            b
        };
        let (call, reading, lately, fresh, glance, folders) = (
            section("call"),
            section("reading"),
            section("lately"),
            section("fresh"),
            section("glance"),
            section("folders"),
        );
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.add_css_class("desk");
        page.append(&mast);
        for part in [&call, &reading, &lately, &glance, &fresh, &folders] {
            page.append(part);
        }
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&Column::new(&page, 960))
            .build();
        root.add_css_class("room");

        let me = Rc::new(Self {
            root,
            lamp,
            switch: switch.clone(),
            greeting,
            line,
            call,
            reading,
            lately,
            fresh,
            glance,
            folders,
            card: RefCell::default(),
            last: RefCell::default(),
            asked: RefCell::default(),
        });
        let desk = Rc::downgrade(&me);
        switch.connect_clicked(move |_| {
            if let Some(me) = desk.upgrade() {
                me.ask(Ask::Lamp);
            }
        });
        me
    }

    pub fn connect_asked(&self, f: impl Fn(Ask) + 'static) {
        self.asked.replace(Some(Rc::new(f)));
    }

    /// Follow the lamp, which any window may have turned.
    pub fn turn_lamp(&self, lit: bool) {
        self.lamp.turn(lit);
        print::name_lamp(&self.switch, lit);
    }

    fn ask(&self, what: Ask) {
        let asked = self.asked.borrow().clone();
        if let Some(asked) = asked {
            asked(what);
        }
    }

    fn on_click(self: &Rc<Self>, b: &gtk::Button, what: impl Fn(&gtk::Button) -> Ask + 'static) {
        let desk = Rc::downgrade(self);
        b.connect_clicked(move |b| {
            if let Some(me) = desk.upgrade() {
                me.ask(what(b));
            }
        });
    }

    /// The card a closing document goes back to, when it is there.
    #[must_use]
    pub fn reading_card(&self) -> Option<gtk::Widget> {
        self.card
            .borrow()
            .clone()
            .filter(|_| self.reading.is_visible())
    }

    /// Show `view`, rebuilding only the parts it changes.
    pub fn show(self: &Rc<Self>, view: View) {
        let hour = glib::DateTime::now_local().map_or(12, |t| t.hour());
        self.greeting.set_label(match view.shelf {
            Shelf::None if view.visits.is_empty() => "Welcome to your carrel.",
            _ => library::greeting(hour),
        });
        self.line.set_label(&standfirst(&view));
        let last = self.last.borrow_mut().take();
        let last = last.as_ref();
        let moved = last.is_none_or(|l| l.root != view.root);
        if last.is_none_or(|l| l.shelf != view.shelf || moved) {
            self.fill_call(&view);
        }
        // Times drift with the clock: a card that would say another is new.
        let ticked = last.is_none_or(|l| whens(l) != whens(&view));
        let held = self.held();
        if ticked
            || last.is_none_or(|l| {
                l.visits != view.visits || l.fresh != view.fresh || l.start != view.start
            })
        {
            self.fill_reading(&view);
            self.fill_lately(&view);
            self.fill_fresh(&view);
        }
        if last.is_none_or(|l| l.overview != view.overview) || moved {
            self.fill_glance(&view);
        }
        if last.is_none_or(|l| l.places != view.places) || moved {
            self.fill_folders(&view);
        }
        if let Some((part, name)) = held {
            take_up(&part, &name);
        }
        self.last.replace(Some(view));
    }

    /// The part of the page the keyboard is in, and the name of what it is
    /// on, so that it can be found again among new widgets.
    fn held(&self) -> Option<(gtk::Box, glib::GString)> {
        let focus = self.root.root()?.focus()?;
        [
            &self.reading,
            &self.lately,
            &self.fresh,
            &self.glance,
            &self.folders,
        ]
        .into_iter()
        .find(|part| focus.is_ancestor(*part))
        .map(|part| (part.clone(), focus.widget_name()))
    }

    fn fill_call(self: &Rc<Self>, view: &View) {
        clear(&self.call);
        let empty = view.library.as_ref().is_some_and(|l| l.is_empty());
        let text = match &view.shelf {
            Shelf::None => {
                "Choose a folder, and every Markdown document in it, and in the folders \
                 inside it, will be laid out here to read."
                    .to_string()
            }
            Shelf::Gone(why) => format!(
                "{} can’t be opened: {why}. Choose another folder, or put it back and it \
                 will return by itself.",
                view.root
                    .as_deref()
                    .map_or_else(|| "That folder".into(), library::place_path)
            ),
            Shelf::Ready if empty => "There is no Markdown in this folder yet. Anything \
                                      written here will appear by itself."
                .to_string(),
            Shelf::Ready | Shelf::Looking => {
                self.call.set_visible(false);
                return;
            }
        };
        let words = gtk::Label::new(Some(&text));
        words.set_wrap(true);
        words.set_xalign(0.0);
        words.set_max_width_chars(60);
        let folder =
            print::word_button(Some("carrel-folder-symbolic"), "Open a _folder…", "primary");
        let file = print::word_button(Some("carrel-page-symbolic"), "Open a _document…", "");
        self.on_click(&folder, |_| Ask::ChooseFolder);
        self.on_click(&file, |_| Ask::ChooseFile);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        row.append(&folder);
        row.append(&file);
        self.call.append(&words);
        self.call.append(&row);
        self.call.set_visible(true);
    }

    fn fill_reading(self: &Rc<Self>, view: &View) {
        clear(&self.reading);
        self.card.replace(None);
        let (path, glance, permille, foot, head, go) = match (view.visits.first(), &view.start) {
            (Some((v, g)), _) => (
                &v.path,
                g,
                v.permille,
                [
                    progress(v),
                    whereabouts(&v.path),
                    library::ago(v.at, view.now),
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
                match v.permille {
                    Some(READ..) => "You finished",
                    Some(_) => "Pick up where you left off",
                    None => "Last opened",
                },
                match v.permille {
                    Some(READ..) => "Read again",
                    Some(_) => "Keep reading",
                    None => "Open again",
                },
            ),
            (None, Some((d, g))) => (
                &d.path,
                g,
                None,
                whereabouts(&d.path),
                "A good place to start",
                "Start reading",
            ),
            _ => {
                self.reading.set_visible(false);
                return;
            }
        };
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.append(&text(&glance.title, "title", 2));
        if !glance.excerpt.is_empty() {
            words.append(&text(&glance.excerpt, "excerpt", 3));
        }
        let foot_row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        foot_row.add_css_class("foot");
        let pill = gtk::Label::new(Some(go));
        pill.add_css_class("pill");
        foot_row.append(&pill);
        let foot = text(&foot, "small", 1);
        foot.set_hexpand(true);
        foot_row.append(&foot);
        words.append(&foot_row);
        let face = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        face.append(&words);
        if let Some(p) = permille {
            face.append(&Ribbon::new(p, 30).area);
        }
        let card = print::button(&face, "big");
        card.update_property(&[gtk::accessible::Property::Label(&format!(
            "{go}: {}, {}",
            glance.title,
            foot.label()
        ))]);
        let path = path.clone();
        card.set_widget_name(&path.to_string_lossy());
        self.on_click(&card, move |b| Ask::Open(path.clone(), face_of(b)));
        self.reading.append(&heading(head));
        self.reading.append(&card);
        self.card.replace(Some(face_of(&card)));
        self.reading.set_visible(true);
    }

    fn fill_lately(self: &Rc<Self>, view: &View) {
        clear(&self.lately);
        let rest = view.visits.get(1..).unwrap_or_default();
        self.lately.set_visible(!rest.is_empty());
        if rest.is_empty() {
            return;
        }
        self.lately.append(&heading("Read lately"));
        let flow = flow(4);
        for (v, g) in rest.iter().take(4) {
            // A label asks for the width of all its words, and one card
            // would then take the whole row.
            let narrow = |l: gtk::Label| {
                l.set_max_width_chars(20);
                l
            };
            let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
            words.set_hexpand(true);
            words.append(&narrow(text(&g.title, "title", 3)));
            let excerpt = narrow(text(&g.excerpt, "excerpt", 4));
            excerpt.set_vexpand(true);
            excerpt.set_valign(gtk::Align::Start);
            words.append(&excerpt);
            words.append(&narrow(text(&whereabouts(&v.path), "small", 1)));
            words.append(&text(&library::ago(v.at, view.now), "small", 1));
            let face = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            face.append(&words);
            if let Some(p) = v.permille {
                face.append(&Ribbon::new(p, 14).area);
            }
            let card = print::button(&face, "leaf");
            card.set_tooltip_text(Some(&library::place_path(&v.path)));
            card.update_property(&[gtk::accessible::Property::Label(&format!(
                "{}, {}, {}",
                g.title,
                whereabouts(&v.path),
                library::ago(v.at, view.now)
            ))]);
            let path = v.path.clone();
            card.set_widget_name(&path.to_string_lossy());
            self.on_click(&card, move |b| Ask::Open(path.clone(), face_of(b)));
            add(&flow, &card);
        }
        self.lately.append(&flow);
    }

    fn fill_fresh(self: &Rc<Self>, view: &View) {
        clear(&self.fresh);
        self.fresh.set_visible(!view.fresh.is_empty());
        if view.fresh.is_empty() {
            return;
        }
        self.fresh.append(&heading("Latest changes"));
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.add_css_class("ledger");
        for (d, g) in &view.fresh {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            row.append(&gtk::Image::from_icon_name("carrel-page-symbolic"));
            let title = text(&g.title, "name", 1);
            row.append(&title);
            let rel = text(&d.rel, "small", 1);
            rel.set_hexpand(true);
            rel.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            row.append(&rel);
            let when = gtk::Label::new(Some(&library::ago(library::epoch(d.modified), view.now)));
            when.add_css_class("small");
            row.append(&when);
            let b = gtk::Button::builder().child(&row).build();
            b.add_css_class("entry-row");
            let path = d.path.clone();
            b.set_widget_name(&path.to_string_lossy());
            self.on_click(&b, move |b| Ask::Open(path.clone(), b.clone().upcast()));
            list.append(&b);
        }
        self.fresh.append(&list);
    }

    fn fill_glance(self: &Rc<Self>, view: &View) {
        clear(&self.glance);
        let Some(o) = view.overview.as_ref().filter(|o| o.docs > 0) else {
            self.glance.set_visible(false);
            return;
        };
        let name = view
            .root
            .as_deref()
            .map_or_else(String::new, library::place_name);
        self.glance.append(&heading(&format!("{name} at a glance")));
        let stats = flow(4);
        // Numbers take no focus, but a flow box says it did: Tab would stop
        // here for good.
        stats.set_can_focus(false);
        stats.add_css_class("stats");
        let documents = if o.docs == 1 { "document" } else { "documents" };
        let folders = if o.folders == 1 { "folder" } else { "folders" };
        for (figure, unit) in [
            (library::figure(o.docs), documents),
            (library::figure(o.folders), folders),
            (library::figure(o.changed), "changed this week"),
            library::reading_time(o.minutes),
        ] {
            let cell = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let figure = gtk::Label::new(Some(&figure));
            figure.add_css_class("figure");
            figure.set_xalign(0.0);
            cell.append(&figure);
            cell.append(&text(unit, "small", 1));
            add(&stats, &cell);
        }
        self.glance.append(&stats);
        if o.spines.len() > 1 {
            self.glance.append(&self.shelf(o));
        }
        self.glance.set_visible(true);
    }

    /// The library's folders as books: the more in one, the bigger it is.
    fn shelf(self: &Rc<Self>, o: &Overview) -> gtk::Widget {
        let books = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        books.add_css_class("books");
        books.set_valign(gtk::Align::End);
        let most = o.spines.iter().map(|s| s.count).max().unwrap_or(1).max(1);
        for (i, s) in o.spines.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let size = (s.count as f64).sqrt() / (most as f64).sqrt();
            // Room for the title, whatever the size.
            let least = 74 + 7 * i32::try_from(s.name.chars().count().min(12)).unwrap_or(12);
            #[allow(clippy::cast_possible_truncation)]
            let (w, h) = (
                (30.0 + 26.0 * size) as i32,
                ((92.0 + 84.0 * size) as i32).max(least),
            );
            let book = print::button(&print::spine(&s.name, w, h), "book");
            book.set_valign(gtk::Align::End);
            // The shelf hides a book until it stands up on it.
            book.set_overflow(gtk::Overflow::Hidden);
            book.add_css_class(["b0", "b1", "b2", "b3", "b4"][i % 5]);
            let says = format!(
                "{}: {}",
                s.name,
                library::count(s.count, "document", "documents")
            );
            book.set_tooltip_text(Some(&says));
            book.update_property(&[gtk::accessible::Property::Label(&says)]);
            let folder = s.folder;
            self.on_click(&book, move |_| Ask::Reveal(folder));
            books.append(&book);
        }
        if o.hidden > 0 {
            let more = gtk::Button::with_label(&format!(
                "and {}",
                library::count(o.hidden, "more folder", "more folders")
            ));
            more.add_css_class("quiet");
            more.set_action_name(Some("win.sidebar-open"));
            more.set_valign(gtk::Align::End);
            more.set_margin_start(12);
            more.set_margin_bottom(8);
            books.append(&more);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .child(&books)
            .build();
        let plank = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        plank.add_css_class("plank");
        let shelf = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shelf.add_css_class("shelf");
        shelf.append(&scroll);
        shelf.append(&plank);
        shelf.upcast()
    }

    fn fill_folders(self: &Rc<Self>, view: &View) {
        clear(&self.folders);
        let others: Vec<&PathBuf> = view
            .places
            .iter()
            .filter(|p| Some(*p) != view.root.as_ref())
            .collect();
        // With no other folder to go to there is only "Choose a folder",
        // which the drawer has, and the invitation above where one shows.
        self.folders.set_visible(!others.is_empty());
        self.folders.append(&heading("Your other folders"));
        let flow = flow(5);
        flow.set_homogeneous(false);
        flow.set_halign(gtk::Align::Start);
        for p in others {
            let b = print::word_button(Some("carrel-folder-symbolic"), "", "tab");
            set_words(&b, &library::place_name(p));
            b.set_tooltip_text(Some(&library::place_path(p)));
            let p = p.clone();
            self.on_click(&b, move |_| Ask::Folder(p.clone()));
            add(&flow, &b);
        }
        let b = print::word_button(None, "Open another _folder…", "tab");
        self.on_click(&b, |_| Ask::ChooseFolder);
        add(&flow, &b);
        self.folders.append(&flow);
    }
}

/// Every time the page tells, as it tells it.
fn whens(view: &View) -> Vec<String> {
    let visits = view.visits.iter().map(|(v, _)| v.at);
    let fresh = view.fresh.iter().map(|(d, _)| library::epoch(d.modified));
    visits
        .chain(fresh)
        .map(|at| library::ago(at, view.now))
        .collect()
}

/// Put the keyboard on what is called `name` in `part`, or on the first
/// thing there that takes it.
fn take_up(part: &gtk::Box, name: &str) {
    fn find(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if w.widget_name() == name && w.is_focusable() {
            return Some(w.clone());
        }
        std::iter::successors(w.first_child(), WidgetExt::next_sibling).find_map(|c| find(&c, name))
    }
    let lost = part
        .root()
        .and_then(|r| r.focus())
        .is_none_or(|f| !f.is_ancestor(part));
    if lost {
        match find(part.upcast_ref(), name) {
            Some(w) => {
                w.grab_focus();
            }
            None => {
                part.child_focus(gtk::DirectionType::TabForward);
            }
        }
    }
}

/// The sentence under the greeting.
fn standfirst(view: &View) -> String {
    let place = view.root.as_deref().map(library::place_path);
    match (&view.shelf, place, &view.overview) {
        (Shelf::Looking, Some(p), _) => format!("Looking through {p}…"),
        (Shelf::Ready, Some(p), Some(o)) if o.docs > 0 => {
            format!("{} in {p}", library::count(o.docs, "document", "documents"))
        }
        _ => "A quiet place to read your Markdown.".into(),
    }
}

fn progress(v: &Visit) -> String {
    let Some(p) = v.permille else {
        return String::new();
    };
    match v.words {
        Some(w) => crate::reading::progress(w, p),
        None => format!("{}%", p / 10),
    }
}

/// `plan.md in docs`: a file's name and its folder's.
fn whereabouts(path: &Path) -> String {
    let name = path.file_name().map_or_else(String::new, |n| {
        carrel_state::clip::line(&n.to_string_lossy())
    });
    match path.parent() {
        Some(dir) => format!("{name} in {}", library::place_name(dir)),
        None => name,
    }
}

fn face_of(b: &gtk::Button) -> gtk::Widget {
    b.child().unwrap_or_else(|| b.clone().upcast())
}

fn set_words(b: &gtk::Button, words: &str) {
    let label = b
        .child()
        .and_then(|f| f.last_child())
        .and_downcast::<gtk::Label>();
    if let Some(label) = label {
        label.set_use_underline(false);
        label.set_label(words);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        label.set_max_width_chars(24);
    }
}

fn clear(b: &gtk::Box) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

fn heading(words: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .label(words)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    l.add_css_class("eyebrow");
    l
}

fn text(words: &str, class: &str, lines: i32) -> gtk::Label {
    let l = gtk::Label::new(Some(words));
    l.add_css_class(class);
    l.set_xalign(0.0);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    if lines > 1 {
        l.set_wrap(true);
        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        l.set_lines(lines);
    }
    l
}

fn flow(most: u32) -> gtk::FlowBox {
    let f = gtk::FlowBox::new();
    f.set_selection_mode(gtk::SelectionMode::None);
    f.set_homogeneous(true);
    f.set_min_children_per_line(1);
    f.set_max_children_per_line(most);
    f.set_column_spacing(18);
    f.set_row_spacing(18);
    f
}

/// Put `w` in `f` so that Tab lands on `w` itself, not first on its cell.
fn add(f: &gtk::FlowBox, w: &impl IsA<gtk::Widget>) {
    let cell = gtk::FlowBoxChild::new();
    cell.set_child(Some(w));
    cell.set_focusable(false);
    f.append(&cell);
}
