//! How the window looks: the inks, the type, the style sheet, and whether
//! the lamp is lit.
//!
//! The look is the logo's: a mid-century screen print. Flat inks inside dark
//! outlines, and a second plate printed a little off register. Everything
//! that can be pressed has that second plate: it slides out as the pointer
//! arrives and snaps home under a press (`window.css`).

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::OnceLock,
};

use gtk4::{self as gtk, gdk, prelude::*};

use crate::stage::Inks;

const STYLE: &str = include_str!("window.css");

/// Every ink, by day and by lamplight. The names are the style sheet's.
const INKS: &[(&str, &str, &str)] = &[
    ("room", "#eadcb9", "#13231b"),
    ("paper", "#fbf5e4", "#1d3027"),
    ("ink", "#15251c", "#f1e7cd"),
    // The outline of things, softer than text by lamplight.
    ("line", "#15251c", "#07100b"),
    ("dim", "#565d4b", "#b1b69f"),
    ("rule", "#cfc09a", "#35493d"),
    ("deep", "#17452f", "#0c1912"),
    ("cream", "#f6edd6", "#f1e7cd"),
    ("green", "#1a7f54", "#3cb582"),
    ("ongreen", "#fffaf0", "#07100b"),
    ("ochre", "#dd9425", "#d08a22"),
    ("sun", "#ffcb3d", "#ffcb3d"),
    ("tomato", "#c8472a", "#e06a4a"),
    ("ontomato", "#fffaf0", "#07100b"),
    // Tomato as text, and ochre as a focus ring: more ink than the flats.
    ("mark", "#a83a20", "#f2906f"),
    ("focus", "#a05c05", "#e5a23a"),
];

const FONTS: &[(&str, &[u8])] = &[
    ("Caprasimo.ttf", include_bytes!("../fonts/Caprasimo.ttf")),
    ("Figtree.ttf", include_bytes!("../fonts/Figtree.ttf")),
    ("Literata.ttf", include_bytes!("../fonts/Literata.ttf")),
    (
        "Literata-Italic.ttf",
        include_bytes!("../fonts/Literata-Italic.ttf"),
    ),
];

macro_rules! icons {
    ($($name:literal),*) => {
        &[$((
            concat!("carrel-", $name, "-symbolic.svg"),
            include_bytes!(concat!("../icons/carrel-", $name, "-symbolic.svg")) as &[u8],
        )),*]
    };
}

const ICONS: &[(&str, &[u8])] = icons!(
    "back", "chevron", "find", "drawer", "folder", "page", "desk", "lamp", "up", "down", "folds"
);

/// Where the fonts and icons were put, once they are on disk.
static ASSETS: OnceLock<PathBuf> = OnceLock::new();

type Listener = Rc<dyn Fn(bool)>;

thread_local! {
    static LIT: Cell<bool> = const { Cell::new(false) };
    static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    static LISTENERS: RefCell<Vec<(u64, Listener)>> = const { RefCell::new(Vec::new()) };
}

/// Put the fonts and icons where fontconfig, GTK and WebKit can read them:
/// all three want files. In the cache, since they can always be written
/// again; without one, installed fonts stand in.
///
/// Call it before GTK starts: a font added after the first text is laid out
/// is not found.
pub fn unpack() {
    let Some(dir) = carrel_state::scan::cache_dir().map(|d| d.join("desktop-1")) else {
        return;
    };
    let icons = dir.join("icons/hicolor/scalable/actions");
    let put = |dir: &Path, name: &str, bytes: &[u8]| -> std::io::Result<()> {
        let to = dir.join(name);
        // The bytes, not only the length: a build with a changed icon must
        // not wear the last one's.
        if std::fs::read(&to).is_ok_and(|old| old == bytes) {
            return Ok(());
        }
        // Whole or not at all: another window may be starting too.
        let tmp = dir.join(format!(".{name}.{}", std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &to)
    };
    let all = || -> std::io::Result<()> {
        std::fs::create_dir_all(&icons)?;
        for (name, bytes) in FONTS {
            put(&dir, name, bytes)?;
        }
        for (name, bytes) in ICONS {
            put(&icons, name, bytes)?;
        }
        Ok(())
    };
    if let Err(e) = all() {
        eprintln!("carrel-gtk: could not unpack the fonts and icons: {e}");
        return;
    }
    for (name, _) in FONTS {
        if !carrel_appfonts::add(&dir.join(name)) {
            eprintln!("carrel-gtk: could not load the font {name}");
        }
    }
    let _ = ASSETS.set(dir);
}

/// The `@font-face` rules for a page, naming the unpacked files.
#[must_use]
pub fn font_faces() -> String {
    let Some(dir) = ASSETS.get() else {
        return String::new();
    };
    [
        ("Carrel Display", "Caprasimo.ttf", "normal", "400"),
        ("Carrel Text", "Literata.ttf", "normal", "400 700"),
        ("Carrel Text", "Literata-Italic.ttf", "italic", "400 700"),
        ("Carrel Label", "Figtree.ttf", "normal", "300 900"),
    ]
    .map(|(family, file, style, weight)| {
        format!(
            "@font-face{{font-family:\"{family}\";src:url(\"{}\");font-style:{style};\
             font-weight:{weight}}}",
            crate::reading::file_uri(&dir.join(file))
        )
    })
    .concat()
}

/// Dress the display. `lit` is what was saved, or `None` to begin as the
/// desktop is: dark, lamp on.
pub fn start(lit: Option<bool>) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    if let Some(dir) = ASSETS.get() {
        gtk::IconTheme::for_display(&display).add_search_path(dir.join("icons"));
    }
    let provider = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    PROVIDER.with_borrow_mut(|p| *p = Some(provider));
    LIT.set(lit.unwrap_or_else(desktop_is_dark));
    dress();
}

/// Whether the desktop's own theme is dark: its text is light. This is the
/// one answer every theme gives the same way, whether dark came from the
/// theme's name, the dark preference or the desktop's color scheme. Asked of
/// a bare window, which none of this program's style touches.
#[must_use]
pub fn desktop_is_dark() -> bool {
    let c = gtk::Window::new().color();
    0.2126 * c.red() + 0.7152 * c.green() + 0.0722 * c.blue() > 0.5
}

fn dress() {
    let lit = LIT.get();
    let mut css = String::new();
    for (name, day, night) in INKS {
        let ink = if lit { night } else { day };
        css.push_str(&format!("@define-color {name} {ink};\n"));
    }
    css.push_str(STYLE);
    PROVIDER.with_borrow(|p| {
        if let Some(p) = p {
            load(p, &css);
        }
    });
}

#[allow(deprecated)] // `load_from_string` is GTK 4.12.
fn load(provider: &gtk::CssProvider, css: &str) {
    provider.load_from_data(css);
}

/// Whether the lamp is on: light ink on dark paper.
#[must_use]
pub fn is_lit() -> bool {
    LIT.get()
}

/// Turn the lamp on or off in every window.
pub fn set_lit(lit: bool) {
    if LIT.replace(lit) == lit {
        return;
    }
    dress();
    let all: Vec<Listener> = LISTENERS.with_borrow(|l| l.iter().map(|(_, f)| f.clone()).collect());
    for f in all {
        f(lit);
    }
}

/// Be told when the lamp changes, until the id is given to [`forget`].
pub fn listen(f: impl Fn(bool) + 'static) -> u64 {
    thread_local!(static NEXT: Cell<u64> = const { Cell::new(0) });
    let id = NEXT.replace(NEXT.get() + 1);
    LISTENERS.with_borrow_mut(|l| l.push((id, Rc::new(f))));
    id
}

pub fn forget(id: u64) {
    LISTENERS.with_borrow_mut(|l| l.retain(|(i, _)| *i != id));
}

/// One ink, as it is now.
#[must_use]
pub fn ink(name: &str) -> gdk::RGBA {
    INKS.iter()
        .find(|(n, _, _)| *n == name)
        .and_then(|(_, day, night)| gdk::RGBA::parse(if is_lit() { *night } else { *day }).ok())
        .unwrap_or(gdk::RGBA::BLACK)
}

#[must_use]
pub fn page_inks() -> Inks {
    Inks {
        paper: ink("paper"),
        ink: ink("line"),
        plate: ink("ochre"),
    }
}

/// Set the drawing color of `cr`.
pub fn dip(cr: &gtk::cairo::Context, c: &gdk::RGBA) {
    cr.set_source_rgba(
        f64::from(c.red()),
        f64::from(c.green()),
        f64::from(c.blue()),
        f64::from(c.alpha()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(hex: &str) -> f64 {
        let part = |i: usize| {
            let c = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_reads_against_everything_it_is_printed_on() {
        let of = |name: &str, lit: bool| {
            let (_, d, n) = INKS.iter().find(|(n, _, _)| *n == name).unwrap();
            if lit { *n } else { *d }
        };
        for lit in [false, true] {
            for (text, on) in [
                ("ink", "room"),
                ("ink", "paper"),
                ("dim", "room"),
                ("dim", "paper"),
                ("cream", "deep"),
                ("ongreen", "green"),
                ("ontomato", "tomato"),
                ("mark", "paper"),
            ] {
                let c = contrast(of(text, lit), of(on, lit));
                assert!(c >= 4.5, "{text} on {on}, lamp {lit}: {c:.2}");
            }
            for on in ["room", "paper"] {
                let c = contrast(of("focus", lit), of(on, lit));
                assert!(c >= 3.0, "the focus ring on {on}, lamp {lit}: {c:.2}");
            }
        }
    }

    #[test]
    fn the_style_sheet_uses_only_inks_there_are() {
        for word in STYLE.split('@').skip(1) {
            let name: String = word
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            assert!(
                name == "keyframes" || INKS.iter().any(|(n, _, _)| *n == name),
                "@{name}"
            );
        }
    }
}
