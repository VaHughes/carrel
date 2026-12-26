//! Things printed on the window: the button with a plate behind it, the
//! lamp, the ribbon that shows how far a document was read, and the spines
//! on the shelf.

use std::{f64::consts::PI, rc::Rc};

use gtk4::{self as gtk, cairo, pango, prelude::*};

use crate::{
    look::{self, dip},
    motion::{Motion, PLAY},
};

/// A button whose face lifts off its plate. The face moves, not the button:
/// a button that slid from under the pointer would flicker at its edge.
#[must_use]
pub fn button(face: &impl IsA<gtk::Widget>, class: &str) -> gtk::Button {
    face.as_ref().add_css_class("face");
    let b = gtk::Button::new();
    b.set_child(Some(face));
    b.add_css_class("print");
    if !class.is_empty() {
        b.add_css_class(class);
    }
    b
}

/// A printed button with words on it, and an icon before them.
#[must_use]
pub fn word_button(icon: Option<&str>, text: &str, class: &str) -> gtk::Button {
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    face.set_halign(gtk::Align::Center);
    if let Some(icon) = icon {
        face.append(&gtk::Image::from_icon_name(icon));
    }
    let label = gtk::Label::with_mnemonic(text);
    face.append(&label);
    let b = button(&face, class);
    label.set_mnemonic_widget(Some(&b));
    b
}

/// The desk lamp, 220 by 190. Turning it on or off swings its shade.
pub struct Lamp {
    pub area: gtk::DrawingArea,
    /// 0 off, 1 on, and past 1 while the glow settles.
    glow: Rc<Motion>,
    swing: Rc<Motion>,
}

/// Say what pressing a lamp does. The drawing is a lamp, the words are not:
/// a lamp that is on makes the window dark, which nobody should have to
/// work out.
pub fn name_lamp(b: &gtk::Button, lit: bool) {
    let says = if lit {
        "Switch to the light look"
    } else {
        "Switch to the dark look"
    };
    b.set_tooltip_text(Some(&format!("{says} (Ctrl+L)")));
    b.update_property(&[gtk::accessible::Property::Label(says)]);
}

impl Lamp {
    #[must_use]
    pub fn new() -> Self {
        let area = gtk::DrawingArea::new();
        area.set_content_width(220);
        area.set_content_height(190);
        let glow = Motion::new(if look::is_lit() { 1.0 } else { 0.0 });
        let swing = Motion::new(0.0);
        let (g, s) = (glow.clone(), swing.clone());
        area.set_draw_func(move |_, cr, w, h| {
            let k = (f64::from(w) / 220.0).min(f64::from(h) / 190.0);
            cr.scale(k, k);
            lamp(cr, g.value(), s.value());
        });
        Self { area, glow, swing }
    }

    /// Match the lamp to the look, with a swing when it changes.
    pub fn turn(&self, lit: bool) {
        let area = self.area.downgrade();
        let draw = move |_, _| {
            if let Some(a) = area.upgrade() {
                a.queue_draw();
            }
        };
        self.glow
            .to(&self.area, if lit { 1.0 } else { 0.0 }, PLAY, draw.clone());
        self.nudge();
    }

    /// Set the shade swinging.
    pub fn nudge(&self) {
        let area = self.area.downgrade();
        self.swing.jump(if self.swing.value() > 0.0 {
            -0.13
        } else {
            0.13
        });
        self.swing.to(&self.area, 0.0, PLAY, move |_, _| {
            if let Some(a) = area.upgrade() {
                a.queue_draw();
            }
        });
    }

    /// Where the bulb is, in the lamp's own coordinates.
    #[must_use]
    pub fn bulb(&self) -> (f64, f64) {
        let k = f64::from(self.area.width()) / 220.0;
        (72.0 * k, 92.0 * k)
    }
}

fn lamp(cr: &cairo::Context, glow: f64, swing: f64) {
    let (line, green, ochre, sun, deep, cream) = (
        look::ink("line"),
        look::ink("green"),
        look::ink("ochre"),
        look::ink("sun"),
        look::ink("deep"),
        look::ink("cream"),
    );
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_line_cap(cairo::LineCap::Round);

    // The base, off its plate like everything else.
    let base = |dx: f64, dy: f64| {
        cr.save().ok();
        cr.translate(166.0 + dx, 172.0 + dy);
        cr.scale(1.0, 0.27);
        cr.arc(0.0, 0.0, 44.0, 0.0, 2.0 * PI);
        cr.restore().ok();
    };
    base(5.0, 4.0);
    dip(cr, &ochre);
    cr.fill().ok();
    base(0.0, 0.0);
    dip(cr, &deep);
    cr.fill_preserve().ok();
    dip(cr, &line);
    cr.set_line_width(3.5);
    cr.stroke().ok();

    // The arm, outlined by drawing it twice.
    for (width, color) in [(14.0, &line), (7.5, &ochre)] {
        cr.move_to(166.0, 168.0);
        cr.line_to(184.0, 92.0);
        cr.curve_to(189.0, 68.0, 160.0, 48.0, 126.0, 42.0);
        cr.set_line_width(width);
        dip(cr, color);
        cr.stroke().ok();
    }

    // The head hangs from the end of the arm, tipped toward the desk.
    cr.save().ok();
    cr.translate(118.0, 36.0);
    cr.rotate(0.62 + swing);

    if glow > 0.02 {
        // Rays first, so the shade covers where they start.
        cr.save().ok();
        cr.translate(0.0, 52.0);
        cr.scale(glow.max(0.0), glow.max(0.0));
        let points = 22;
        for i in 0..=points {
            let a = PI * (0.03 + 0.94 * f64::from(i) / f64::from(points));
            let r = if i % 2 == 0 { 45.0 } else { 34.0 };
            cr.line_to(a.cos() * r * 1.12, a.sin() * r);
        }
        cr.close_path();
        dip(cr, &sun);
        cr.fill().ok();
        cr.set_line_width(3.4);
        dip(cr, &if look::is_lit() { cream } else { line });
        for i in 0..9 {
            let a = PI * (0.10 + 0.80 * f64::from(i) / 8.0);
            let far = if i % 2 == 0 { 63.0 } else { 58.0 };
            cr.move_to(a.cos() * 51.0 * 1.12, a.sin() * 51.0);
            cr.line_to(a.cos() * far * 1.12, a.sin() * far);
        }
        cr.stroke().ok();
        cr.restore().ok();
    }

    // The bulb.
    cr.arc(0.0, 50.0, 17.0, 0.0, 2.0 * PI);
    let lit = glow.clamp(0.0, 1.0);
    dip(cr, &cream);
    cr.fill_preserve().ok();
    cr.set_source_rgba(
        f64::from(sun.red()),
        f64::from(sun.green()),
        f64::from(sun.blue()),
        lit,
    );
    cr.fill_preserve().ok();
    dip(cr, &line);
    cr.set_line_width(3.5);
    cr.stroke().ok();

    // The shade.
    let shade = || {
        cr.move_to(-17.0, -6.0);
        cr.line_to(17.0, -6.0);
        cr.curve_to(30.0, 6.0, 46.0, 28.0, 50.0, 46.0);
        cr.curve_to(28.0, 54.0, -28.0, 54.0, -50.0, 46.0);
        cr.curve_to(-46.0, 28.0, -30.0, 6.0, -17.0, -6.0);
        cr.close_path();
    };
    cr.save().ok();
    cr.translate(4.0, -3.0);
    shade();
    dip(cr, &deep);
    cr.fill().ok();
    cr.restore().ok();
    shade();
    dip(cr, &green);
    cr.fill_preserve().ok();
    dip(cr, &line);
    cr.set_line_width(3.5);
    cr.stroke().ok();
    // A strip of light on the glass.
    cr.move_to(-31.0, 34.0);
    cr.curve_to(-27.0, 22.0, -20.0, 11.0, -13.0, 4.0);
    dip(cr, &cream);
    cr.set_line_width(3.0);
    cr.stroke().ok();
    // The cap.
    cr.rectangle(-12.0, -22.0, 24.0, 16.0);
    dip(cr, &green);
    cr.fill_preserve().ok();
    dip(cr, &line);
    cr.set_line_width(3.5);
    cr.stroke().ok();
    cr.restore().ok();
}

/// A bookmark ribbon hanging from the top edge of a page: the further the
/// document was read, the longer it is.
pub struct Ribbon {
    pub area: gtk::DrawingArea,
    length: Rc<Motion>,
}

impl Ribbon {
    #[must_use]
    pub fn new(permille: u16, width: i32) -> Self {
        let area = gtk::DrawingArea::new();
        area.set_content_width(width);
        area.set_vexpand(true);
        area.set_can_target(false);
        let length = Motion::new(f64::from(permille) / 1000.0);
        let l = length.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (f64::from(w), f64::from(h));
            let at = l.value().clamp(0.0, 1.0);
            // Something shows from the first line, or a ribbon that has
            // barely begun looks like a flaw in the paper.
            let end = (w * 1.1 + (h - w * 1.1) * at).min(h);
            let notch = w * 0.42;
            cr.move_to(0.5, -4.0);
            cr.line_to(w - 0.5, -4.0);
            cr.line_to(w - 0.5, end);
            cr.line_to(w / 2.0, end - notch);
            cr.line_to(0.5, end);
            cr.close_path();
            dip(cr, &look::ink(if at >= 0.98 { "green" } else { "tomato" }));
            cr.fill_preserve().ok();
            dip(cr, &look::ink("line"));
            cr.set_line_width(1.8);
            cr.stroke().ok();
        });
        Self { area, length }
    }

    pub fn set(&self, permille: u16) {
        let to = f64::from(permille) / 1000.0;
        if (self.length.target() - to).abs() < 1e-6 {
            return;
        }
        let area = self.area.downgrade();
        self.length
            .to(&self.area, to, crate::motion::QUICK, move |_, _| {
                if let Some(a) = area.upgrade() {
                    a.queue_draw();
                }
            });
    }
}

/// A book's spine with its title running up it. The colors come from the
/// style sheet; this draws the bands and the title in the text color.
#[must_use]
pub fn spine(title: &str, width: i32, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(width);
    area.set_content_height(height);
    area.add_css_class("spine");
    let title = title.to_string();
    area.set_draw_func(move |a, cr, w, h| {
        let (w, h) = (f64::from(w), f64::from(h));
        dip(cr, &a.color());
        for y in [9.0, 13.0, h - 13.0] {
            cr.rectangle(0.0, y, w, 2.0);
        }
        cr.fill().ok();
        let layout = a.create_pango_layout(Some(&title));
        let mut font = pango::FontDescription::from_string("Figtree");
        font.set_weight(pango::Weight::Bold);
        font.set_absolute_size(13.0 * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        layout.set_ellipsize(pango::EllipsizeMode::End);
        #[allow(clippy::cast_possible_truncation)]
        layout.set_width(((h - 44.0).max(10.0) * f64::from(pango::SCALE)) as i32);
        let (_, th) = layout.pixel_size();
        cr.translate(w / 2.0 - f64::from(th) / 2.0, h - 22.0);
        cr.rotate(-PI / 2.0);
        pangocairo::functions::show_layout(cr, &layout);
    });
    area
}

/// The guide lines of a tree row `depth` folders down.
pub fn draw_guides(cr: &cairo::Context, depth: i32, height: i32) {
    dip(cr, &look::ink("rule"));
    for i in 0..depth {
        cr.rectangle(f64::from(i * STEP) + 9.0, 0.0, 1.5, f64::from(height));
    }
    cr.fill().ok();
}

/// How far each folder indents what is in it.
pub const STEP: i32 = 18;
