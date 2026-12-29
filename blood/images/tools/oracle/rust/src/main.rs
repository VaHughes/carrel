//! The Rust side of the images oracle. A pack is records of a u32 length,
//! least byte first, and that many bytes. Every answer is a line.
use image::{DynamicImage, ImageBuffer, imageops::FilterType};
use ratatui::{buffer::{Buffer, CellDiffOption}, layout::Rect, style::Color, widgets::StatefulWidget};
use ratatui_image::{FontSize, StatefulImage, picker::{Picker, ProtocolType}, protocol::{StatefulProtocol, StatefulProtocolType, kitty::StatefulKitty}};
use std::io::Write;

fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf29ce484222325, |h, x| (h ^ u64::from(*x)).wrapping_mul(0x100000001b3)) }
fn pack(path: &str) -> Vec<Vec<u8>> {
    let b = std::fs::read(path).unwrap();
    let (mut i, mut out) = (0, vec![]);
    while i < b.len() { let n = u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize; out.push(b[i + 4..i + 4 + n].to_vec()); i += 4 + n; }
    out
}
/// `carrel::images::decode_one`, of bytes.
fn decode(b: &[u8]) -> Result<DynamicImage, String> {
    let mut r = image::ImageReader::new(std::io::BufReader::new(std::io::Cursor::new(b))).with_guessed_format().map_err(|e| e.to_string())?;
    let mut l = image::Limits::default();
    l.max_image_width = Some(8192); l.max_image_height = Some(8192); l.max_alloc = Some(256 * 1024 * 1024);
    r.limits(l);
    r.decode().map_err(|e| e.to_string())
}
/// Samples of 16 bits least byte first.
fn show(i: &DynamicImage) -> String { format!("{:?} {} {} {:016x}", i.color(), i.width(), i.height(), fnv(i.as_bytes())) }
fn quiet<T>(f: impl FnOnce() -> T) -> Option<T> { std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok() }

/// An image both sides make alike: `form` 0 is noise, 1 a slope, 2 blocks, 3 noise of few alphas.
fn made(color: &str, form: u32, w: u32, h: u32, seed: u64) -> DynamicImage {
    let (n, alpha, wide) = match color { "L8" => (1, false, false), "La8" => (2, true, false), "Rgb8" => (3, false, false), "Rgba8" => (4, true, false), "L16" => (1, false, true), "La16" => (2, true, true), "Rgb16" => (3, false, true), _ => (4, true, true) };
    let mut s = seed;
    let mut next = || { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (s >> 48) as u16 };
    let mut v: Vec<u16> = vec![];
    for y in 0..h { for x in 0..w { for c in 0..n {
        let r = next();
        let a = alpha && c == n - 1;
        v.push(match form {
            0 => r,
            1 => if a { ((x * 11 + y) * 181) as u16 } else { ((x * 3 + y * 5 + c * 70) * 257) as u16 },
            2 => { let k = (u64::from(x / 9) * 7919 + u64::from(y / 9) * 104729 + u64::from(c) * 1299709 + seed).wrapping_mul(0x9E3779B97F4A7C15); if a { if k >> 63 == 1 { 65535 } else { 0 } } else { (k >> 48) as u16 } }
            _ => if a { [0, 0x7F7F, 0x8080, 0xFFFF][(r & 3) as usize] } else { r },
        });
    } } }
    let b = |v: Vec<u16>| v.into_iter().map(|x| (x >> 8) as u8).collect::<Vec<_>>();
    if wide { match n { 1 => DynamicImage::ImageLuma16(ImageBuffer::from_vec(w, h, v).unwrap()), 2 => DynamicImage::ImageLumaA16(ImageBuffer::from_vec(w, h, v).unwrap()), 3 => DynamicImage::ImageRgb16(ImageBuffer::from_vec(w, h, v).unwrap()), _ => DynamicImage::ImageRgba16(ImageBuffer::from_vec(w, h, v).unwrap()) } }
    else { match n { 1 => DynamicImage::ImageLuma8(ImageBuffer::from_vec(w, h, b(v)).unwrap()), 2 => DynamicImage::ImageLumaA8(ImageBuffer::from_vec(w, h, b(v)).unwrap()), 3 => DynamicImage::ImageRgb8(ImageBuffer::from_vec(w, h, b(v)).unwrap()), _ => DynamicImage::ImageRgba8(ImageBuffer::from_vec(w, h, b(v)).unwrap()) } }
}
fn color(c: Color) -> String { match c { Color::Reset => "r".into(), Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"), Color::Indexed(i) => format!("i{i}"), _ => "n".into() } }
fn cells(b: &Buffer) -> String {
    let mut s = String::new();
    for c in b.content() {
        s += &format!("{}|{}|{}|{}|{}|{}\n", c.symbol(), color(c.fg), color(c.bg), color(c.underline_color), c.modifier.bits(), match c.diff_option { CellDiffOption::None => "-".into(), CellDiffOption::Skip => "s".into(), CellDiffOption::AlwaysUpdate => "a".into(), CellDiffOption::ForcedWidth(n) => format!("w{n}") });
    }
    s
}
/// A buffer that already holds something, so that what is left alone shows.
fn ground(w: u16, h: u16) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, w, h));
    for y in 0..h { for x in 0..w { let c = b.cell_mut((x, y)).unwrap(); c.set_symbol(["a", "b", "é"][usize::from((x + y) % 3)]); c.fg = Color::Indexed((x % 7) as u8); c.bg = Color::Rgb(y as u8, 1, 2); c.modifier = ratatui::style::Modifier::BOLD; } }
    b
}
fn protocol(name: &str, tmux: bool, id: u32, font: (u16, u16), img: DynamicImage) -> StatefulProtocol {
    #[allow(deprecated)]
    let mut p = Picker::from_fontsize(FontSize::new(font.0, font.1));
    p.set_protocol_type(match name { "half" => ProtocolType::Halfblocks, "sixel" => ProtocolType::Sixel, "iterm" => ProtocolType::Iterm2, _ => ProtocolType::Kitty });
    let kind = match p.new_resize_protocol(DynamicImage::new_rgb8(1, 1)).protocol_type_owned() {
        StatefulProtocolType::Sixel(mut s) => { s.is_tmux = tmux; StatefulProtocolType::Sixel(s) }
        StatefulProtocolType::ITerm2(mut s) => { s.is_tmux = tmux; StatefulProtocolType::ITerm2(s) }
        StatefulProtocolType::Kitty(_) => StatefulProtocolType::Kitty(StatefulKitty::new(id, tmux)),
        k => k,
    };
    StatefulProtocol::new(img, FontSize::new(font.0, font.1), None, kind)
}
/// `I` makes an image, `F` decodes a record, `T` and `R` shrink and resize it,
/// `P` takes a protocol for it and `D` paints that; `V` paints and shows all.
fn ops(script: &str, files: &[Vec<u8>], o: &mut impl Write) {
    let mut img = DynamicImage::new_rgb8(1, 1);
    let mut p: Option<StatefulProtocol> = None;
    for line in std::fs::read_to_string(script).unwrap().lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| f[i].parse::<u32>().unwrap();
        match f[0] {
            "I" => { img = made(f[1], n(2), n(3), n(4), u64::from(n(5))); writeln!(o, "{}", show(&img)).unwrap(); }
            "F" => { match decode(&files[n(1) as usize]) { Ok(i) => { img = i; writeln!(o, "{}", show(&img)).unwrap(); } Err(e) => writeln!(o, "err {e}").unwrap() } }
            "T" => { let r = if img.width() <= n(1).max(1) { img.clone() } else { img.thumbnail(n(1).max(1), u32::MAX) }; writeln!(o, "{}", show(&r)).unwrap(); }
            "R" => { let r = img.resize_exact(n(1), n(2), if f[3] == "n" { FilterType::Nearest } else { FilterType::Triangle }); writeln!(o, "{}", show(&r)).unwrap(); }
            "8" => writeln!(o, "{:016x} {:016x}", fnv(&img.to_rgb8()), fnv(&img.to_rgba8())).unwrap(),
            "P" => { p = Some(protocol(f[1], f[2] == "1", n(3), (n(4) as u16, n(5) as u16), img.clone())); writeln!(o, "P").unwrap(); }
            "D" | "V" => {
                let m = |i: usize| n(i) as u16;
                let mut b = ground(m(1), m(2));
                let got = quiet(|| StatefulImage::new().render(Rect::new(m(3), m(4), m(5), m(6)), &mut b, p.as_mut().unwrap()));
                let c = cells(&b);
                if got.is_none() { writeln!(o, "PANIC").unwrap() } else if f[0] == "V" { writeln!(o, "{c}").unwrap() } else { writeln!(o, "{} {:016x}", c.len(), fnv(c.as_bytes())).unwrap() }
            }
            _ => unreachable!("{line}"),
        }
    }
}
/// Which protocol an environment chooses: `NAME=value` parts split on 0x1F.
fn choice(path: &str, o: &mut impl Write) {
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.arg("choice1").env_clear().env("PATH", "/nonexistent");
        for kv in line.split('\u{1f}').filter(|s| !s.is_empty()) { let (k, v) = kv.split_once('=').unwrap(); c.env(k, v); }
        o.write_all(&c.output().unwrap().stdout).unwrap();
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    std::panic::set_hook(Box::new(|_| {}));
    let mut o = std::io::BufWriter::new(std::io::stdout().lock());
    match a[1].as_str() {
        "decode" => for b in pack(&a[2]) { let r = quiet(|| match decode(&b) { Ok(i) => format!("ok {}", show(&i)), Err(e) => format!("err {}", e.replace('\n', "\\n")) }); writeln!(o, "{}", r.unwrap_or("PANIC".into())).unwrap(); },
        // As Blood's own `image` gives them: straight RGBA of 8 bits.
        "rgba" => for b in pack(&a[2]) { let r = quiet(|| match decode(&b) { Ok(i) => format!("{} {} {:016x}", i.width(), i.height(), fnv(&i.to_rgba8())), Err(_) => "err".into() }); writeln!(o, "{}", r.unwrap_or("PANIC".into())).unwrap(); },
        "ops" => ops(&a[2], &a.get(3).map_or(vec![], |p| pack(p)), &mut o),
        "choice" => choice(&a[2], &mut o),
        "choice1" => {
            #[allow(deprecated)]
            let p = Picker::from_fontsize(FontSize::new(8, 16));
            let t = matches!(p.new_resize_protocol(DynamicImage::new_rgb8(1, 1)).protocol_type_owned(), StatefulProtocolType::ITerm2(i) if i.is_tmux);
            writeln!(o, "{:?} {t}", p.protocol_type()).unwrap();
        }
        // Decode, shrink and paint once each, by the clock.
        "time" => for b in pack(&a[2]) {
            let reps: u32 = a[3].parse().unwrap();
            let mut best = [f64::MAX; 3];
            let mut size = String::new();
            for _ in 0..reps {
                let t = std::time::Instant::now();
                let i = match decode(&b) { Ok(i) => i, Err(e) => { size = e; break } };
                best[0] = best[0].min(t.elapsed().as_secs_f64() * 1e3);
                size = format!("{:?} {}x{}", i.color(), i.width(), i.height());
                let t = std::time::Instant::now();
                let i = if i.width() <= 2560 { i } else { i.thumbnail(2560, u32::MAX) };
                best[1] = best[1].min(t.elapsed().as_secs_f64() * 1e3);
                let mut p = protocol(&a[4], false, 7, (10, 20), i);
                let mut b = Buffer::empty(Rect::new(0, 0, 200, 60));
                let t = std::time::Instant::now();
                StatefulImage::new().render(Rect::new(0, 0, 200, 60), &mut b, &mut p);
                best[2] = best[2].min(t.elapsed().as_secs_f64() * 1e3);
            }
            writeln!(o, "{size} decode {:.2} shrink {:.2} paint {:.2}", best[0], best[1], best[2]).unwrap();
        },
        m => panic!("{m}"),
    }
}
