//! Draws the frame after a step and says all of it.
//! `blood/carrel/src/oracle_frame_tests.blood` does the same and explains it.
use std::collections::HashMap;
use std::fmt::Write as _;

use carrel::app::App;
use carrel::render::{Painted, declare_wide_cells, draw_full};
use carrel::theme;
use carrel_core::BlockIdx;
use image::{DynamicImage, RgbImage};
use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::style::Color;
use ratatui::{Terminal, backend::TestBackend};
use ratatui_image::{FontSize, picker::{Picker, ProtocolType}};
use ratatui_image::protocol::{StatefulProtocol, StatefulProtocolType, kitty::StatefulKitty};

use crate::quoted;

pub struct Look { pub on: bool, pub kitty: bool, pub pictures: HashMap<BlockIdx, StatefulProtocol>, pub size: Option<(u16, u16)>, id: u32 }
impl Default for Look {
    fn default() -> Self { Self { on: false, kitty: false, pictures: HashMap::new(), size: None, id: 1000 } }
}

pub fn paint(palette: i64, mono: bool) {
    assert!(theme::set_theme("terminal"));
    for _ in 0..palette % 17 { theme::cycle_theme(); }
    theme::set_mono(mono);
}

impl Look {
    pub fn put(&mut self, b: BlockIdx, w: u32, h: u32, k: u32) {
        let img = RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7 + k * 31) as u8, (y * 5) as u8, (x ^ y) as u8]));
        let font = FontSize::new(8, 16);
        #[allow(deprecated)]
        let mut p = Picker::from_fontsize(font);
        p.set_protocol_type(if self.kitty { ProtocolType::Kitty } else { ProtocolType::Halfblocks });
        let kind = match p.new_resize_protocol(DynamicImage::new_rgb8(1, 1)).protocol_type_owned() {
            StatefulProtocolType::Kitty(_) => StatefulProtocolType::Kitty(StatefulKitty::new(self.id, false)),
            k => k,
        };
        self.id += 1;
        self.pictures.insert(b, StatefulProtocol::new(DynamicImage::ImageRgb8(img), font, None, kind));
    }

    pub fn draw(&mut self, app: &App, o: &mut String) {
        let mut painted = Painted::default();
        let mut got = None;
        let (cols, rows) = self.size.take().unwrap_or((app.cols, app.rows));
        let mut t = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        t.draw(|f| {
            draw_full(f, app, &mut painted, &mut self.pictures);
            declare_wide_cells(f);
            got = Some(f.buffer_mut().clone());
        }).unwrap();
        say_buffer(o, &got.unwrap());
        say_painted(o, &painted);
    }
}

impl Look {
    /// What `draw` does to the frame, with nothing said.
    pub fn time(&mut self, app: &App) {
        let mut painted = Painted::default();
        let mut buf = None;
        let mut t = Terminal::new(TestBackend::new(app.cols, app.rows)).unwrap();
        t.draw(|f| {
            draw_full(f, app, &mut painted, &mut self.pictures);
            declare_wide_cells(f);
            buf = Some(f.area());
        }).unwrap();
        std::hint::black_box((painted, buf));
    }
}

fn ink(o: &mut String, c: Color) {
    match c {
        Color::Reset => o.push('r'),
        Color::Rgb(r, g, b) => write!(o, "#{r:02x}{g:02x}{b:02x}").unwrap(),
        Color::Indexed(i) => write!(o, "i{i}").unwrap(),
        c => write!(o, "{c:?}").unwrap(),
    }
}

fn say_buffer(o: &mut String, b: &Buffer) {
    let mut last = None;
    for y in 0..b.area.height {
        write!(o, "r{y} ").unwrap();
        for x in 0..b.area.width {
            let c = &b[(x, y)];
            let look = (c.fg, c.bg, c.underline_color, c.modifier.bits());
            if last != Some(look) {
                o.push('«');
                ink(o, c.fg);
                o.push(' ');
                ink(o, c.bg);
                o.push(' ');
                ink(o, c.underline_color);
                write!(o, " {}»", c.modifier.bits()).unwrap();
                last = Some(look);
            }
            let s = c.symbol();
            if s.chars().count() == 1 { o.push_str(s) } else { write!(o, "⟦{s}⟧").unwrap() }
            match c.diff_option {
                CellDiffOption::None => {}
                CellDiffOption::Skip => o.push_str("⟦skip⟧"),
                CellDiffOption::AlwaysUpdate => o.push_str("⟦always⟧"),
                CellDiffOption::ForcedWidth(n) => write!(o, "⟦w{n}⟧").unwrap(),
            }
        }
        o.push('\n');
    }
}

/// An action by its names and numbers.
fn words(a: &carrel::action::Action) -> String {
    let s = format!("{a:?}");
    s.split(|c: char| "(){}, \"".contains(c)).filter(|w| !w.is_empty() && !w.ends_with(':')
        // Newtypes: their name is no part of the number.
        && !["BlockIdx", "NodeId", "LinkId"].contains(w)).collect::<Vec<_>>().join(" ")
}

fn say_painted(o: &mut String, p: &Painted) {
    for l in &p.links {
        write!(o, "link {},{} {} ", l.x, l.y, l.w).unwrap();
        quoted(o, &l.text);
        o.push(' ');
        quoted(o, &l.url);
        for c in [l.style.fg, l.style.bg, l.style.underline_color] {
            o.push(' ');
            if let Some(c) = c { ink(o, c) } else { o.push('-') }
        }
        writeln!(o, " {} {}", l.style.add_modifier.bits(), l.style.sub_modifier.bits()).unwrap();
    }
    for t in p.targets.as_slice() {
        writeln!(o, "target {},{} {}x{} z{} {}", t.zone.x, t.zone.y, t.zone.w, t.zone.h, t.z, words(&t.action)).unwrap();
    }
}
