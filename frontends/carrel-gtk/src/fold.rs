//! Two one-child containers: `Fold`, a row that can be part of its height,
//! and `Column`, which keeps a page of widgets to a readable width.

use gtk4::{glib, prelude::*, subclass::prelude::*};
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    pub struct Fold {
        /// How much of the child's height shows, 0 to 1.
        pub share: Cell<f64>,
        /// The tree row this widget shows now.
        pub item: RefCell<Option<glib::BoxedAnyObject>>,
    }

    impl Default for Fold {
        fn default() -> Self {
            Self {
                share: Cell::new(1.0),
                item: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Fold {
        const NAME: &'static str = "CarrelFold";
        type Type = super::Fold;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Fold {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_overflow(gtk4::Overflow::Hidden);
        }
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Fold {
        fn measure(&self, o: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.obj().first_child() else {
                return (0, 0, -1, -1);
            };
            let (min, natural, _, _) = child.measure(o, for_size);
            if o == gtk4::Orientation::Horizontal {
                return (min, natural, -1, -1);
            }
            #[allow(clippy::cast_possible_truncation)]
            let part = |n: i32| (f64::from(n) * self.share.get()).round() as i32;
            (part(min), part(natural), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(child) = self.obj().first_child() {
                let (min, natural, _, _) = child.measure(gtk4::Orientation::Vertical, width);
                let full = if self.share.get() >= 1.0 {
                    height.max(min)
                } else {
                    natural
                };
                child.allocate(width, full, -1, None);
            }
        }
    }

    pub struct Column {
        pub widest: Cell<i32>,
    }

    impl Default for Column {
        fn default() -> Self {
            Self {
                widest: Cell::new(1000),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Column {
        const NAME: &'static str = "CarrelColumn";
        type Type = super::Column;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Column {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Column {
        fn request_mode(&self) -> gtk4::SizeRequestMode {
            gtk4::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.obj().first_child() else {
                return (0, 0, -1, -1);
            };
            if o == gtk4::Orientation::Horizontal {
                let (min, natural, _, _) = child.measure(o, -1);
                (min, natural.min(self.widest.get()).max(min), -1, -1)
            } else {
                let width = if for_size < 0 {
                    -1
                } else {
                    for_size.min(self.widest.get())
                };
                let (min, natural, _, _) = child.measure(o, width);
                (min, natural, -1, -1)
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(child) = self.obj().first_child() {
                let w = width.min(self.widest.get());
                #[allow(clippy::cast_precision_loss)]
                let left = gtk4::graphene::Point::new(((width - w) / 2) as f32, 0.0);
                let at = gtk4::gsk::Transform::new().translate(&left);
                child.allocate(w, height, -1, Some(at));
            }
        }
    }
}

glib::wrapper! {
    pub struct Fold(ObjectSubclass<imp::Fold>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

glib::wrapper! {
    pub struct Column(ObjectSubclass<imp::Column>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Fold {
    #[must_use]
    pub fn new(child: &impl IsA<gtk4::Widget>) -> Self {
        let me: Self = glib::Object::new();
        child.as_ref().set_parent(&me);
        me
    }

    pub fn set_share(&self, share: f64) {
        let share = share.clamp(0.0, 1.0);
        #[allow(clippy::float_cmp)]
        if self.imp().share.replace(share) != share {
            self.queue_resize();
        }
    }

    pub fn set_item(&self, item: Option<glib::BoxedAnyObject>) {
        self.imp().item.replace(item);
    }

    #[must_use]
    pub fn item(&self) -> Option<glib::BoxedAnyObject> {
        self.imp().item.borrow().clone()
    }
}

impl Column {
    /// Keep `child` centered and at most `widest` pixels across.
    #[must_use]
    pub fn new(child: &impl IsA<gtk4::Widget>, widest: i32) -> Self {
        let me: Self = glib::Object::new();
        me.imp().widest.set(widest);
        child.as_ref().set_parent(&me);
        me
    }
}
