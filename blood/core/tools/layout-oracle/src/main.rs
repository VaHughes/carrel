//! What the Rust layout answers, one line a case, for the Blood port to match.
//! See run.sh. `config` must agree with the Blood dumper's `rows`.

use carrel_core::layout::{self, oracle, Division, RowKind};
use carrel_core::hyphen::{self, Hyphenation};
use carrel_core::{Inline, Style};
use std::fmt::Write as _;
use std::io::{BufWriter, Write};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn texts(p: &str) -> Vec<String> {
    std::fs::read_to_string(p).unwrap().lines().map(|l| {
        let b: Vec<u8> = (0..l.len() / 2).map(|i| u8::from_str_radix(&l[2 * i..2 * i + 2], 16).unwrap()).collect();
        String::from_utf8(b).unwrap()
    }).collect()
}
fn hex(s: &str) -> String { s.bytes().fold(String::new(), |mut o, b| { write!(o, "{b:02x}").unwrap(); o }) }

fn describe(t: &str) -> String {
    let mut o = String::new();
    for (p, m) in unicode_linebreak::linebreaks(t) { write!(o, "{p}{}", if m == unicode_linebreak::BreakOpportunity::Mandatory { "!" } else { " " }).unwrap(); }
    o.push('|');
    for (p, m) in oracle::opportunities(t) { write!(o, "{p}{}", if m { "!" } else { " " }).unwrap(); }
    o.push('|');
    for (p, g) in t.grapheme_indices(true) { write!(o, "{}:{}:{} ", p + g.len(), UnicodeWidthStr::width(g), layout::cluster_width(g)).unwrap(); }
    write!(o, "|{} {}", UnicodeWidthStr::width(t), layout::display_width(t)).unwrap();
    o
}
fn config(c: usize, n: usize) -> (Division, bool, Hyphenation, Vec<Inline>, u16, Option<u16>, u32) {
    use Division::*; use Hyphenation::*;
    match c {
        0 => (Fill, false, Off, vec![], 0, None, 0),
        1 => (Fill, true, Off, vec![], 0, None, 0),
        2 => (Fill, false, English, vec![], 0, None, 0),
        3 => (Fill, false, English, (0..n as u32 / 48 + 1).map(|k| Inline { doc: 1000 + k * 48..1000 + k * 48 + 16, style: Style::CODE, link: None }).collect(), 3, None, 1000),
        4 => (Overwide, false, Off, vec![], 0, None, 0),
        5 => (Overwide, false, English, vec![], 0, None, 0),
        6 => (Never, false, English, vec![], 0, None, 0),
        7 => (Never, true, Off, vec![], 5, None, 0),
        8 => (Fill, false, Off, vec![], 2, Some(9), 0),
        9 => (Fill, false, German, vec![], 0, None, 0),
        10 => (Overwide, true, English, vec![], 0, None, 0),
        _ => unreachable!(),
    }
}
fn rows(t: &str, c: usize, width: u16) -> String {
    let (d, code, soft, inl, indent, meta, base) = config(c, t.len());
    let mut o = String::new();
    let n = oracle::rows(t, d, code, soft, &inl, indent, meta, base, width, |r| {
        let RowKind::Text { first_in_block, continued, hyphen, split } = r.kind else { unreachable!() };
        write!(o, "{}-{}@{}", r.doc.start, r.doc.end, r.indent).unwrap();
        for (b, s) in [(first_in_block, "f"), (continued, "c"), (hyphen, "h"), (split, "m")] { if b { o.push_str(s) } }
        o.push(' ');
    });
    write!(o, "={n}").unwrap();
    o
}
fn fnv(s: &str) -> u64 { s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3)) }

fn cols(t: &str) -> String {
    let mut o = String::new();
    let n = t.len() as u32;
    let base = 7u32; let indent = 3u16;
    let mut all = vec![];
    for a in 0..=n + 8 { for len in [0u32, 1, 2, 5] {
        let (x, y) = layout::cols_for_doc_range(t, base, indent, &(a..a + len));
        write!(o, "{x}-{y} ").unwrap();
    } }
    o.push('|');
    for step in [2u32, 3, 5, 11] {
        all.clear();
        let mut a = step % 4; while a < n + 12 { all.push(a..a + step.div_ceil(2)); a += step; }
        for (x, y) in layout::cols_for_doc_ranges(t, base, indent, &all) { write!(o, "{x}-{y} ").unwrap(); }
    }
    o.push('|');
    for c in 0..layout::display_width(t).saturating_add(6).min(200) { let (a, b) = layout::cluster_at_col(t, base, indent, c); write!(o, "{a}-{b} ").unwrap(); }
    o
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut out = BufWriter::new(std::fs::File::create(a.last().unwrap()).unwrap());
    match a[0].as_str() {
        "scalars" => for cp in 0..0x110000u32 {
            let Some(c) = char::from_u32(cp) else { continue };
            let s = c.to_string();
            writeln!(out, "{cp:x} {}{} {} {} {}", u8::from(c.is_alphabetic()), u8::from(c.is_whitespace()), describe(&s), describe(&format!("a{c}日")), describe(&format!("-{c}\u{301}1"))).unwrap();
        },
        "texts" => for t in texts(&a[1]) { writeln!(out, "{}", describe(&t)).unwrap() },
        "cols" => for t in texts(&a[1]) { writeln!(out, "{}", cols(&t)).unwrap() },
        "chunks" => for t in texts(&a[1]) { writeln!(out, "{:?}", oracle::chunks(&t)).unwrap() },
        "rows" => {
            for t in texts(&a[1]) { for c in 0..11 {
                for w in 1..=120 { write!(out, "{:x} ", fnv(&rows(&t, c, w))).unwrap(); }
                writeln!(out).unwrap();
            } }
            let mut f = std::fs::File::create(&a[2]).unwrap();
            for ((l, w), r) in hyphen::WORDS.lock().unwrap().iter() {
                match r { Some(r) => writeln!(f, "w {l} {} {} {}", hex(w), r.start, r.end), None => writeln!(f, "w {l} {} - -", hex(w)) }.unwrap();
            }
            for ((l, w), r) in hyphen::POINTS.lock().unwrap().iter() {
                writeln!(f, "d {l} {} {}", hex(w), r.iter().map(|(i, b)| format!("{i}:{b}")).collect::<Vec<_>>().join(",")).unwrap();
            }
        }
        "golden" => for (i, t) in texts(&a[1]).iter().enumerate() { for c in 0..11 { for w in a[2].split(',') {
            writeln!(out, "{i} {c} {w} {}", rows(t, c, w.parse().unwrap())).unwrap();
        } } },
        "show" => { let t = &texts(&a[1])[a[2].parse::<usize>().unwrap()]; writeln!(out, "{}", rows(t, a[3].parse().unwrap(), a[4].parse().unwrap())).unwrap(); }
        _ => panic!(),
    }
}
