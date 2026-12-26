//! The window's two halves: a drawer on the left and the room beside it.
//!
//! Showing or hiding the drawer sizes the room once, at the start, and then
//! only slides both across: a page of text laid out again at every frame is
//! what makes sidebars stutter. In a narrow window the drawer comes in over
//! the room instead of pushing it.

use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

use gtk4::{self as gtk, gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};

use crate::motion::{Motion, QUICK};

/// Below this width the drawer covers the room.
const NARROW: i32 = 780;
const HANDLE: i32 = 8;
const LEAST: i32 = 210;
const MOST: i32 = 560;

mod imp {
    use super::*;

    pub struct Split {
        pub drawer: OnceCell<gtk::Widget>,
        pub room: OnceCell<gtk::Widget>,
        pub handle: OnceCell<gtk::Widget>,
        pub shown: Cell<bool>,
        pub width: Cell<i32>,
        pub motion: Rc<Motion>,
        /// Whether it was narrow when last laid out, and who to tell when
        /// that changes.
        pub over: Cell<Option<bool>>,
        pub on_narrow: OnceCell<Rc<dyn Fn()>>,
    }

    impl Default for Split {
        fn default() -> Self {
            Self {
                drawer: OnceCell::new(),
                room: OnceCell::new(),
                handle: OnceCell::new(),
                shown: Cell::new(false),
                width: Cell::new(300),
                motion: Motion::new(0.0),
                over: Cell::new(None),
                on_narrow: OnceCell::new(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Split {
        const NAME: &'static str = "CarrelSplit";
        type Type = super::Split;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Split {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Split {
        fn measure(&self, o: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(room) = self.room.get() else {
                return (0, 0, -1, -1);
            };
            if o == gtk::Orientation::Horizontal {
                let (min, natural, _, _) = room.measure(o, for_size);
                (min.max(LEAST + 60), natural.max(LEAST + 60), -1, -1)
            } else {
                let (min, natural, _, _) = room.measure(o, -1);
                let drawer = self.drawer.get().map_or(0, |d| d.measure(o, -1).0);
                (min.max(drawer), natural.max(drawer), -1, -1)
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let (Some(drawer), Some(room), Some(handle)) =
                (self.drawer.get(), self.room.get(), self.handle.get())
            else {
                return;
            };
            let over = width < NARROW;
            if self.over.replace(Some(over)) != Some(over)
                && let Some(tell) = self.on_narrow.get().cloned()
            {
                // Not from here: a layout must not ask for another.
                glib::idle_add_local_once(move || tell());
            }
            let least = drawer.measure(gtk::Orientation::Horizontal, -1).0;
            let wide = self.wide(width).max(least);
            #[allow(clippy::cast_possible_truncation)]
            let shown = (self.motion.value() * f64::from(wide)) as f32;
            #[allow(clippy::cast_precision_loss)]
            let slide = |x: f32| gsk::Transform::new().translate(&graphene::Point::new(x, 0.0));
            #[allow(clippy::cast_precision_loss)]
            let wide_f = wide as f32;
            drawer.set_child_visible(self.shown.get() || self.motion.is_running());
            if drawer.is_child_visible() {
                drawer.allocate(wide, height, -1, Some(slide(shown - wide_f)));
            }
            let least = room.measure(gtk::Orientation::Horizontal, -1).0;
            let (x, w) = match (over, self.shown.get()) {
                (true, _) => (0.0, width),
                (false, true) => (shown, width - wide),
                (false, false) => (shown, width),
            };
            room.allocate(w.max(least), height, -1, Some(slide(x)));
            handle.set_child_visible(self.shown.get());
            if self.shown.get() {
                #[allow(clippy::cast_precision_loss)]
                let half = (HANDLE / 2) as f32;
                handle.allocate(HANDLE, height, -1, Some(slide(shown - half)));
            }
        }
    }

    impl Split {
        pub fn wide(&self, of: i32) -> i32 {
            self.width
                .get()
                .clamp(LEAST, MOST)
                .min((of - 48).max(LEAST))
        }
    }
}

glib::wrapper! {
    pub struct Split(ObjectSubclass<imp::Split>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Split {
    #[must_use]
    pub fn new(drawer: &impl IsA<gtk::Widget>, room: &impl IsA<gtk::Widget>) -> Self {
        let me: Self = glib::Object::new();
        me.set_overflow(gtk::Overflow::Hidden);
        let handle = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        handle.add_css_class("handle");
        handle.set_cursor(gdk::Cursor::from_name("col-resize", None).as_ref());
        let drag = gtk::GestureDrag::new();
        let from = Rc::new(Cell::new(0));
        let (split, start) = (me.downgrade(), from.clone());
        drag.connect_drag_begin(move |_, _, _| {
            if let Some(me) = split.upgrade() {
                start.set(me.imp().wide(me.width()));
            }
        });
        // The handle moves under the pointer as it drags, so the distance is
        // read in the split's own coordinates.
        let split = me.downgrade();
        let grip = handle.downgrade();
        drag.connect_drag_update(move |g, dx, _| {
            let (Some(me), Some(grip)) = (split.upgrade(), grip.upgrade()) else {
                return;
            };
            let Some((x, _)) = g.start_point() else {
                return;
            };
            #[allow(clippy::cast_possible_truncation)]
            let here = graphene::Point::new((x + dx) as f32, 0.0);
            if let Some(p) = grip.compute_point(&me, &here) {
                #[allow(clippy::cast_possible_truncation)]
                me.imp().width.set((p.x() as i32).clamp(LEAST, MOST));
                me.queue_allocate();
            }
        });
        handle.add_controller(drag);

        // Order of parenting is order of drawing and of clicks: the drawer
        // over the room. Tab goes by place on screen, so it reads left to
        // right all the same.
        room.as_ref().set_parent(&me);
        drawer.as_ref().set_parent(&me);
        handle.set_parent(&me);
        let imp = me.imp();
        let _ = imp.drawer.set(drawer.as_ref().clone());
        let _ = imp.room.set(room.as_ref().clone());
        let _ = imp.handle.set(handle.upcast());

        // A click beside a drawer that covers the room puts it away, and
        // does nothing else.
        let away = gtk::GestureClick::new();
        away.set_propagation_phase(gtk::PropagationPhase::Capture);
        let split = me.downgrade();
        away.connect_pressed(move |g, _, x, _| {
            if let Some(me) = split.upgrade()
                && me.covers()
                && x > f64::from(me.imp().wide(me.width()) + HANDLE)
            {
                g.set_state(gtk::EventSequenceState::Claimed);
                me.show_drawer(false);
                let _ = me.activate_action("win.sidebar-closed", None);
            }
        });
        me.add_controller(away);
        me
    }

    /// `f` is told when the window becomes narrow, and when it no longer is.
    pub fn connect_narrow(&self, f: impl Fn() + 'static) {
        let _ = self.imp().on_narrow.set(Rc::new(f));
    }

    #[must_use]
    pub fn is_narrow(&self) -> bool {
        self.width() > 0 && self.width() < NARROW
    }

    /// Whether the drawer is over the room just now.
    #[must_use]
    pub fn covers(&self) -> bool {
        self.is_narrow() && self.imp().shown.get()
    }

    #[must_use]
    pub fn is_shown(&self) -> bool {
        self.imp().shown.get()
    }

    pub fn show_drawer(&self, shown: bool) {
        let imp = self.imp();
        if imp.shown.replace(shown) == shown {
            return;
        }
        let me = self.downgrade();
        imp.motion
            .to(self, if shown { 1.0 } else { 0.0 }, QUICK, move |_, _| {
                if let Some(me) = me.upgrade() {
                    me.queue_allocate();
                }
            });
        self.queue_allocate();
    }
}
