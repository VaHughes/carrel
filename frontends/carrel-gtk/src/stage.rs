//! What plays over the window while it changes: a card growing into its
//! page, a page going back to its card, one page leaving for another, and
//! light spreading from the lamp.
//!
//! The stage lies over everything, takes no clicks, and draws a picture of
//! what was there, so the widgets below can change at once and take as long
//! as they need. It is empty, and costs nothing, the rest of the time.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk4::{self as gtk, gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};

use crate::motion::{self, Feel, LIGHT, Motion, PAGE, QUICK, mix};

/// How long a page may keep the stage waiting before it is shown as it is.
const PATIENCE: Duration = Duration::from_millis(2500);

/// The colors a drawn page takes.
#[derive(Clone, Copy)]
pub struct Inks {
    pub paper: gdk::RGBA,
    pub ink: gdk::RGBA,
    pub plate: gdk::RGBA,
}

/// Which way a page leaves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Onward,
    Back,
    /// It is the same document, read again: no movement, only no flash.
    Stay,
}

enum Act {
    /// A card at `from` grows until it fills `area`, over a picture of what
    /// was there, then gives way to the page.
    Open {
        behind: gdk::Paintable,
        area: graphene::Rect,
        card: gdk::Paintable,
        from: graphene::Rect,
        inks: Inks,
    },
    /// `page`, which filled `area`, shrinks into the card at `to`.
    Close {
        page: gdk::Paintable,
        area: graphene::Rect,
        to: graphene::Rect,
        inks: Inks,
    },
    /// `page` leaves `area`, over the next one.
    Turn {
        page: gdk::Paintable,
        area: graphene::Rect,
        turn: Turn,
    },
    /// `before` is eaten away by a circle growing from `at`.
    Light {
        before: gdk::Paintable,
        at: graphene::Point,
    },
}

mod imp {
    use super::*;

    pub struct Stage {
        pub(super) act: RefCell<Option<Act>>,
        /// The movement, 0 to 1.
        pub go: Rc<Motion>,
        /// How solid the stage still is, 1 to 0.
        pub veil: Rc<Motion>,
        /// The page below is painted, so the stage may clear.
        pub ready: Cell<bool>,
        pub waiting: RefCell<Option<glib::SourceId>>,
    }

    impl Default for Stage {
        fn default() -> Self {
            Self {
                act: RefCell::default(),
                go: Motion::new(0.0),
                veil: Motion::new(1.0),
                ready: Cell::new(false),
                waiting: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "CarrelStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Stage {
        fn constructed(&self) {
            self.parent_constructed();
            let me = self.obj();
            me.set_can_target(false);
            me.set_can_focus(false);
            me.set_visible(false);
            me.set_overflow(gtk::Overflow::Hidden);
        }
        fn dispose(&self) {
            if let Some(id) = self.waiting.take() {
                id.remove();
            }
        }
    }

    impl WidgetImpl for Stage {
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let act = self.act.borrow();
            let Some(act) = act.as_ref() else { return };
            let me = self.obj();
            let (w, h) = (f64::from(me.width()), f64::from(me.height()));
            let t = self.go.value();
            let veil = self.veil.value().clamp(0.0, 1.0);
            match act {
                Act::Open {
                    behind,
                    area,
                    card,
                    from,
                    inks,
                } => {
                    snapshot.push_opacity(veil);
                    draw_in(snapshot, behind, area, area.width(), area.height(), 1.0);
                    let at = between(from, area, t);
                    page(snapshot, &at, t, inks);
                    // The card's own face goes as the page comes.
                    let face = (1.0 - t * 2.2).clamp(0.0, 1.0);
                    if face > 0.0 {
                        draw_in(snapshot, card, &at, from.width(), from.height(), face);
                    }
                    snapshot.pop();
                }
                Act::Close {
                    page: picture,
                    area,
                    to,
                    inks,
                } => {
                    let at = between(area, to, t);
                    let gone = ((t - 0.55) / 0.45).clamp(0.0, 1.0);
                    snapshot.push_opacity(1.0 - gone);
                    page(snapshot, &at, 1.0 - t, inks);
                    draw_in(snapshot, picture, &at, area.width(), area.height(), 1.0);
                    snapshot.pop();
                }
                Act::Turn {
                    page: picture,
                    area,
                    turn,
                } => {
                    let by = match turn {
                        Turn::Onward => -36.0,
                        Turn::Back => 36.0,
                        Turn::Stay => 0.0,
                    };
                    snapshot.push_opacity(veil);
                    snapshot.push_clip(area);
                    let at = area.offset_r((by * (1.0 - veil)) as f32, 0.0);
                    draw_in(snapshot, picture, &at, area.width(), area.height(), 1.0);
                    snapshot.pop();
                    snapshot.pop();
                }
                Act::Light { before, at } => {
                    let (x, y) = (f64::from(at.x()), f64::from(at.y()));
                    let reach = x.max(w - x).hypot(y.max(h - y)) + 2.0;
                    let r = (t.max(0.0) * reach) as f32;
                    let hole = graphene::Rect::new(at.x() - r, at.y() - r, 2.0 * r, 2.0 * r);
                    snapshot.push_mask(gsk::MaskMode::InvertedAlpha);
                    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(hole, r));
                    snapshot.append_color(&gdk::RGBA::BLACK, &hole);
                    snapshot.pop();
                    snapshot.pop();
                    before.snapshot(snapshot, w, h);
                    snapshot.pop();
                }
            }
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn between(a: &graphene::Rect, b: &graphene::Rect, t: f64) -> graphene::Rect {
        let m = |a: f32, b: f32| mix(f64::from(a), f64::from(b), t) as f32;
        graphene::Rect::new(
            m(a.x(), b.x()),
            m(a.y(), b.y()),
            m(a.width(), b.width()).max(1.0),
            m(a.height(), b.height()).max(1.0),
        )
    }

    /// The sheet itself, off its plate and outlined while it is small.
    #[allow(clippy::cast_possible_truncation)]
    fn page(snapshot: &gtk::Snapshot, at: &graphene::Rect, t: f64, inks: &Inks) {
        let small = (1.0 - t).clamp(0.0, 1.0) as f32;
        let shape = gsk::RoundedRect::from_rect(*at, 10.0 * small);
        let lift = (small * (1.0 - small) * 4.0).mul_add(10.0, 4.0 * small);
        snapshot.append_outset_shadow(&shape, &inks.plate, lift, lift, 0.0, 0.0);
        snapshot.push_rounded_clip(&shape);
        snapshot.append_color(&inks.paper, at);
        snapshot.pop();
        if small > 0.02 {
            snapshot.append_border(&shape, &[2.0 * small.sqrt(); 4], &[inks.ink; 4]);
        }
    }

    /// Draw `picture`, `w` by `h` at its own size, scaled to the width of
    /// `at` and cut to it.
    fn draw_in(
        snapshot: &gtk::Snapshot,
        picture: &gdk::Paintable,
        at: &graphene::Rect,
        w: f32,
        h: f32,
        opacity: f64,
    ) {
        let scale = at.width() / w.max(1.0);
        snapshot.push_opacity(opacity);
        snapshot.push_clip(at);
        snapshot.save();
        snapshot.translate(&graphene::Point::new(at.x(), at.y()));
        snapshot.scale(scale, scale);
        picture.snapshot(snapshot, f64::from(w), f64::from(h));
        snapshot.restore();
        snapshot.pop();
        snapshot.pop();
    }
}

glib::wrapper! {
    pub struct Stage(ObjectSubclass<imp::Stage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Stage {
    fn default() -> Self {
        glib::Object::new()
    }
}

/// A picture of `widget` as it is now, which later changes do not touch.
#[must_use]
pub fn picture(widget: &impl IsA<gtk::Widget>) -> gdk::Paintable {
    gtk::WidgetPaintable::new(Some(widget)).current_image()
}

impl Stage {
    fn set(&self, act: Act) {
        let imp = self.imp();
        if let Some(id) = imp.waiting.take() {
            id.remove();
        }
        imp.act.replace(Some(act));
        imp.go.jump(0.0);
        imp.veil.jump(1.0);
        imp.ready.set(false);
        self.set_visible(true);
        self.queue_draw();
    }

    fn clear(&self) {
        let imp = self.imp();
        if let Some(id) = imp.waiting.take() {
            id.remove();
        }
        imp.act.replace(None);
        imp.go.jump(0.0);
        imp.veil.jump(1.0);
        self.set_visible(false);
    }

    /// Run the movement; `arrived` when it is over.
    fn go(&self, feel: Feel, arrived: impl Fn(&Self) + 'static) {
        let me = self.downgrade();
        // The stage was made visible just now and may not be mapped until
        // the next layout; its parent says whether movement is wanted.
        self.imp().go.to(self, 1.0, feel, move |_, done| {
            if let Some(me) = me.upgrade() {
                me.queue_draw();
                if done {
                    arrived(&me);
                }
            }
        });
    }

    fn lift(&self) {
        let me = self.downgrade();
        self.imp().veil.to(self, 0.0, QUICK, move |_, done| {
            if let Some(me) = me.upgrade() {
                me.queue_draw();
                if done {
                    me.clear();
                }
            }
        });
    }

    /// Show the page below if it does not come to say it is ready.
    fn wait(&self) {
        let me = self.downgrade();
        let id = glib::timeout_add_local_once(PATIENCE, move || {
            if let Some(me) = me.upgrade() {
                me.imp().waiting.replace(None);
                me.page_ready();
            }
        });
        if let Some(old) = self.imp().waiting.replace(Some(id)) {
            old.remove();
        }
    }

    /// Grow `card` into a page filling `page`, on top of a picture of
    /// `page` as it is now. It stays until [`Self::page_ready`].
    pub fn open_from(
        &self,
        card: &impl IsA<gtk::Widget>,
        page: &impl IsA<gtk::Widget>,
        inks: Inks,
    ) {
        let (Some(from), Some(area)) = (self.place_of(card), self.place_of(page)) else {
            return;
        };
        if !motion::wanted(page) {
            // Still something to cover: WebKit paints blank frames while a
            // page loads.
            self.hold(page, Turn::Stay);
            return;
        }
        self.set(Act::Open {
            behind: picture(page),
            area,
            card: picture(card),
            from,
            inks,
        });
        self.wait();
        self.go(PAGE, |me| {
            if me.imp().ready.get() {
                me.lift();
            }
        });
    }

    /// The page would not open: put the card back.
    pub fn cancel(&self) {
        let imp = self.imp();
        if !matches!(*imp.act.borrow(), Some(Act::Open { .. })) {
            if imp.act.borrow().is_some() {
                self.page_ready();
            }
            return;
        }
        if let Some(id) = imp.waiting.take() {
            id.remove();
        }
        let me = self.downgrade();
        imp.go.to(self, 0.0, PAGE, move |_, done| {
            if let Some(me) = me.upgrade() {
                me.queue_draw();
                if done {
                    me.clear();
                }
            }
        });
    }

    /// Keep a picture of `page` up until the next page is ready, then let
    /// it go in the direction of `turn`.
    pub fn hold(&self, page: &impl IsA<gtk::Widget>, turn: Turn) {
        let Some(area) = self.place_of(page).filter(|_| page.is_mapped()) else {
            return;
        };
        self.set(Act::Turn {
            page: picture(page),
            area,
            turn,
        });
        self.wait();
    }

    /// Where `widget` is on the stage. Asked of the stage's parent, which it
    /// fills: a stage with nothing on it is not laid out.
    fn place_of(&self, widget: &impl IsA<gtk::Widget>) -> Option<graphene::Rect> {
        widget
            .as_ref()
            .compute_bounds(&self.parent()?)
            .filter(|r| r.width() > 0.0 && r.height() > 0.0)
    }

    /// The page below is painted: whatever is over it may go.
    pub fn page_ready(&self) {
        let imp = self.imp();
        let moving = imp.go.is_running();
        match *imp.act.borrow() {
            Some(Act::Open { .. } | Act::Turn { .. }) => {}
            _ => return,
        }
        if let Some(id) = imp.waiting.take() {
            id.remove();
        }
        // Said twice (a reload while the first page fades) it lifts once.
        if !imp.ready.replace(true) && !moving {
            self.lift();
        }
    }

    /// Send `page`, a picture of what filled `room`, into the card at `to`.
    pub fn close_into(
        &self,
        page: gdk::Paintable,
        room: &impl IsA<gtk::Widget>,
        to: graphene::Rect,
        inks: Inks,
    ) {
        let Some(area) = self.place_of(room).filter(|_| motion::wanted(room)) else {
            return;
        };
        self.set(Act::Close {
            page,
            area,
            to,
            inks,
        });
        self.go(PAGE, Self::clear);
    }

    /// Let the light in from `at`, over a picture of how it was before.
    pub fn light(&self, before: gdk::Paintable, at: graphene::Point) {
        if !self.parent().is_some_and(|p| motion::wanted(&p)) {
            return;
        }
        self.set(Act::Light { before, at });
        self.go(LIGHT, Self::clear);
    }
}
