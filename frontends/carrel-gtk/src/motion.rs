//! Springs. Everything here that moves by hand (CSS moves the rest) moves on
//! one of these: it can be sent somewhere else halfway and carries on from
//! where it is, at the speed it has, and it costs nothing once it stops.

use std::{cell::Cell, rc::Rc};

use gtk4::{self as gtk, glib, prelude::*};

/// How a movement feels: roughly how long it takes, in seconds, and how
/// firmly it stops (1 without overshoot, less for a bounce).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    pub response: f64,
    pub damping: f64,
}

/// Panels and lists: gone before it is noticed.
pub const QUICK: Feel = Feel {
    response: 0.24,
    damping: 1.0,
};
/// A page crossing the window.
pub const PAGE: Feel = Feel {
    response: 0.34,
    damping: 0.92,
};
/// The light spreading from the lamp.
pub const LIGHT: Feel = Feel {
    response: 0.62,
    damping: 1.0,
};
/// Things with some play in them: the lamp, a ribbon.
pub const PLAY: Feel = Feel {
    response: 0.5,
    damping: 0.42,
};

/// A damped spring, solved exactly, so its place depends on the time and
/// never on how many frames were drawn on the way.
#[derive(Clone, Copy, Debug)]
struct Spring {
    to: f64,
    /// Displacement from `to`, and speed, at time zero.
    x: f64,
    v: f64,
    feel: Feel,
}

impl Spring {
    fn at(&self, t: f64) -> (f64, f64) {
        let w = std::f64::consts::TAU / self.feel.response;
        let z = self.feel.damping.clamp(0.05, 1.0);
        let (x, v) = (self.x, self.v);
        let decay = (-z * w * t).exp();
        if z >= 1.0 {
            let c = v + w * x;
            let place = (x + c * t) * decay;
            (self.to + place, (c - w * (x + c * t)) * decay)
        } else {
            let wd = w * (1.0 - z * z).sqrt();
            let c = (v + z * w * x) / wd;
            let (sin, cos) = (wd * t).sin_cos();
            let place = decay * (x * cos + c * sin);
            let speed = decay * ((c * wd - z * w * x) * cos - (x * wd + z * w * c) * sin);
            (self.to + place, speed)
        }
    }
}

/// One moving number.
pub struct Motion {
    spring: Cell<Spring>,
    /// The frame time the spring's time zero was at; unset until the first
    /// frame, since a clock that was asleep still reads its last frame.
    since: Cell<Option<i64>>,
    now: Cell<(f64, f64)>,
    running: Cell<bool>,
    /// Counts runs, so a tick left over from one that was cut short stops.
    run: Cell<u64>,
}

impl Motion {
    #[must_use]
    pub fn new(at: f64) -> Rc<Self> {
        Rc::new(Self {
            spring: Cell::new(Spring {
                to: at,
                x: 0.0,
                v: 0.0,
                feel: QUICK,
            }),
            since: Cell::new(None),
            now: Cell::new((at, 0.0)),
            running: Cell::new(false),
            run: Cell::new(0),
        })
    }

    #[must_use]
    pub fn value(&self) -> f64 {
        self.now.get().0
    }

    #[must_use]
    pub fn target(&self) -> f64 {
        self.spring.get().to
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running.get()
    }

    /// Be at `at`, still, now. A movement under way ends without its last
    /// step.
    pub fn jump(&self, at: f64) {
        self.run.set(self.run.get() + 1);
        self.running.set(false);
        self.now.set((at, 0.0));
        self.spring.set(Spring {
            to: at,
            x: 0.0,
            v: 0.0,
            feel: QUICK,
        });
    }

    /// Move to `to`, telling `step` the place at every frame `widget` draws,
    /// and `true` with the last one. Sent somewhere else on the way, the
    /// movement turns, and the new `step` takes over. With animations turned
    /// off on the desktop, or nothing on screen to move, it arrives at once.
    pub fn to(
        self: &Rc<Self>,
        widget: &impl IsA<gtk::Widget>,
        to: f64,
        feel: Feel,
        step: impl Fn(f64, bool) + 'static,
    ) {
        let (at, speed) = self.now.get();
        if !wanted(widget) {
            self.jump(to);
            step(to, true);
            return;
        }
        self.spring.set(Spring {
            to,
            x: at - to,
            v: speed,
            feel,
        });
        // Turned mid-flight, time runs on from the last frame drawn.
        if !self.running.replace(true) {
            self.since.set(None);
        } else if let Some(clock) = widget.as_ref().frame_clock() {
            self.since.set(Some(clock.frame_time()));
        }
        let run = self.run.get() + 1;
        self.run.set(run);
        let me = Rc::clone(self);
        widget.as_ref().add_tick_callback(move |_, clock| {
            if me.run.get() != run {
                return glib::ControlFlow::Break;
            }
            let frame = clock.frame_time();
            let since = me.since.get().unwrap_or_else(|| {
                // A frame's worth of head start: the first frame moves.
                let since = frame - 8_000;
                me.since.set(Some(since));
                since
            });
            let spring = me.spring.get();
            #[allow(clippy::cast_precision_loss)]
            let t = (frame - since) as f64 / 1e6;
            let (at, speed) = spring.at(t);
            let still = (at - spring.to).abs() < 0.0008 && speed.abs() < 0.02;
            if still || t > 4.0 {
                me.jump(spring.to);
                step(spring.to, true);
                glib::ControlFlow::Break
            } else {
                me.now.set((at, speed));
                step(at, false);
                glib::ControlFlow::Continue
            }
        });
    }
}

/// Follow the desktop's wish for less motion. Newer GTK (4.22) keeps it in a
/// setting of its own and leaves its animations on; turning those off stops
/// the stylesheet's as well as ours. Call once GTK has started.
pub fn follow_desktop() {
    const WISH: &str = "gtk-interface-reduced-motion";
    let Some(settings) = gtk::Settings::default() else {
        return;
    };
    // By name: this builds against GTK 4.10.
    if settings.find_property(WISH).is_none() {
        return;
    }
    let obey = |s: &gtk::Settings| {
        let less = glib::EnumValue::from_value(&s.property_value(WISH))
            .is_some_and(|(_, v)| v.nick() == "reduce");
        if less {
            s.set_gtk_enable_animations(false);
        } else {
            s.reset_property("gtk-enable-animations");
        }
    };
    obey(&settings);
    settings.connect_notify_local(Some(WISH), move |s, _| obey(s));
}

/// Whether a movement of `widget` would be seen, and is wanted.
#[must_use]
pub fn wanted(widget: &impl IsA<gtk::Widget>) -> bool {
    widget.as_ref().is_mapped()
        && gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations())
}

/// `a` to `b` as `t` goes from 0 to 1.
#[must_use]
pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_starts_where_it_is_and_arrives() {
        for feel in [QUICK, PAGE, LIGHT, PLAY] {
            let s = Spring {
                to: 1.0,
                x: -1.0,
                v: 3.0,
                feel,
            };
            let (at, speed) = s.at(0.0);
            assert!(at.abs() < 1e-9 && (speed - 3.0).abs() < 1e-9, "{feel:?}");
            let (at, speed) = s.at(3.0);
            assert!((at - 1.0).abs() < 1e-3 && speed.abs() < 2e-2, "{feel:?}");
        }
    }

    #[test]
    fn the_speed_is_the_slope_of_the_place() {
        for feel in [QUICK, PAGE, PLAY] {
            let s = Spring {
                to: 2.0,
                x: -2.0,
                v: -1.0,
                feel,
            };
            for t in [0.01, 0.1, 0.25] {
                let slope = (s.at(t + 1e-6).0 - s.at(t - 1e-6).0) / 2e-6;
                assert!((slope - s.at(t).1).abs() < 1e-3, "{feel:?} at {t}");
            }
        }
    }

    #[test]
    fn a_firm_spring_does_not_pass_its_mark_and_a_loose_one_does() {
        let run = |feel| {
            let s = Spring {
                to: 1.0,
                x: -1.0,
                v: 0.0,
                feel,
            };
            (0..400)
                .map(|i| s.at(f64::from(i) / 200.0).0)
                .fold(0.0, f64::max)
        };
        assert!(run(QUICK) <= 1.0 + 1e-9);
        assert!(run(PAGE) < 1.01);
        assert!(run(PLAY) > 1.1);
    }

    /// Needs a display and GTK 4.22, so it is run by hand:
    /// `cargo test -- --ignored less_motion`.
    #[test]
    #[ignore = "needs a display"]
    fn a_wish_for_less_motion_turns_gtks_animations_off_and_on_again() {
        gtk::init().unwrap();
        let s = gtk::Settings::default().unwrap();
        follow_desktop();
        assert!(s.is_gtk_enable_animations());
        let wish = |nick| {
            let t = s
                .find_property("gtk-interface-reduced-motion")
                .unwrap()
                .value_type();
            let v = glib::EnumClass::with_type(t)
                .unwrap()
                .to_value_by_nick(nick);
            s.set_property_from_value("gtk-interface-reduced-motion", &v.unwrap());
        };
        wish("reduce");
        assert!(!s.is_gtk_enable_animations());
        wish("no-preference");
        assert!(s.is_gtk_enable_animations());
    }
}
