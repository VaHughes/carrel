//! Writes out what the Rust says, for run.sh to compare with
//! blood-dump/src/main.blood, which has the same modes and explains them.
//! `dump MODE ARCHIVE` prints a hash for each case; `dump MODE ARCHIVE N` prints
//! case N in full.
use carrel_core::*;
use std::fmt::Write as _;
use std::io::Write as _;

fn cases(data: &[u8]) -> Vec<&str> {
    let mut v = vec![];
    let mut i = 0;
    while i < data.len() {
        let n = u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
        v.push(std::str::from_utf8(&data[i + 8..i + 8 + n]).unwrap());
        i += 8 + n;
    }
    v
}

/// A run of numbers both sides draw alike.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) % n
    }
}

fn html(o: &mut String, src: &str) {
    let d = Document::parse(src);
    let p = html::page_with(&d, &|u| (u.len() % 2 == 1).then(|| format!("file:///{u}")));
    o.push_str(&p.html);
    for s in &p.segments {
        write!(o, "\n{}-{}", s.start, s.end).unwrap();
    }
    assert_eq!(html::page(&d).segments, p.segments);
}

/// Up to `n` pieces of `text`, each of 1 to 12 characters.
fn needles(text: &str, dice: &mut Dice, n: u64) -> Vec<String> {
    let at: Vec<usize> = text.char_indices().map(|x| x.0).chain([text.len()]).collect();
    (0..n)
        .map(|_| {
            let a = dice.roll(at.len() as u64) as usize;
            let b = (a + 1 + dice.roll(12) as usize).min(at.len() - 1);
            text[at[a.min(b)]..at[b]].to_string()
        })
        .collect()
}

fn filter(o: &mut String, src: &str, before: &str, n: u64) {
    let d = Document::parse(src);
    let mut dice = Dice(src.len() as u64);
    let mut asked = needles(&d.text, &mut dice, n);
    asked.extend(needles(before, &mut dice, n));
    for needle in asked {
        let Some(f) = source_filter::SourceFilter::new(&needle) else {
            o.push('-');
            continue;
        };
        let found = !search(&d, &needle, true).is_empty();
        let may = f.may_match(src);
        o.push(if may { '1' } else { '0' });
        o.push(if found { 'y' } else { 'n' });
        if found && !may {
            eprintln!("MISS {needle:?} {src:?}");
        }
    }
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn one(mode: &str, v: &[&str], i: usize) -> Option<String> {
    std::panic::catch_unwind(|| {
        let mut o = String::new();
        match mode {
            "html" => html(&mut o, v[i]),
            "filter" => filter(&mut o, v[i], if i == 0 { "" } else { v[i - 1] }, 1),
            "filters" => filter(&mut o, v[i], if i == 0 { "" } else { v[i - 1] }, 12),
            _ => panic!("no such mode"),
        }
        o
    })
    .ok()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    std::panic::set_hook(Box::new(|_| {}));
    let data = std::fs::read(&a[2]).unwrap();
    let v = cases(&data);
    let mut out = std::io::BufWriter::new(std::io::stdout());
    if let Some(n) = a.get(3) {
        let n: usize = n.parse().unwrap();
        eprintln!("{:?}", v[n]);
        write!(out, "{}", one(&a[1], &v, n).unwrap_or("panic\n".into())).unwrap();
        return;
    }
    for i in 0..v.len() {
        match one(&a[1], &v, i) {
            Some(o) if a[1].starts_with("filter") => writeln!(out, "{o}").unwrap(),
            Some(o) => writeln!(out, "{:x}", fnv(&o)).unwrap(),
            None => writeln!(out, "panic").unwrap(),
        }
    }
}
