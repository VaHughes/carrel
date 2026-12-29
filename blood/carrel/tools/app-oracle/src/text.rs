//! What is printed without a screen, and what an operand and a pipe are read as.
use std::fmt::Write as _;
use std::io::{Error, ErrorKind, Read};
use std::path::Path;

use carrel::stream::{Limits, Stop, pump, read_capped, Chunk};
use carrel::{ansi, cli, plain};
use carrel_core::Document;

use crate::{Dice, quoted};

/// Some of `s`, up to `most` bytes, between two characters.
fn some<'a>(s: &'a str, most: u64, dice: &mut Dice) -> &'a str {
    let mut from = dice.roll(s.len() as u64 + 1) as usize;
    while !s.is_char_boundary(from) { from -= 1 }
    let mut to = s.len().min(from + dice.roll(most + 1) as usize);
    while !s.is_char_boundary(to) { to -= 1 }
    &s[from..to]
}

/// `s` with a few bytes spoiled.
fn spoiled(s: &str, dice: &mut Dice) -> Vec<u8> {
    let mut b = s.as_bytes().to_vec();
    if !b.is_empty() {
        for _ in 0..dice.roll(4) {
            let i = dice.roll(b.len() as u64) as usize;
            b[i] = dice.roll(256) as u8;
        }
    }
    b
}

/// Hands out its bytes in pieces of the size given, then fails or ends.
struct Pieces<'a> { data: &'a [u8], size: usize, fails: bool }
impl Read for Pieces<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.data.is_empty() && self.fails { return Err(Error::from(ErrorKind::TimedOut)) }
        let n = self.size.min(self.data.len());
        buf[..n].copy_from_slice(&self.data[..n]);
        self.data = &self.data[n..];
        Ok(n)
    }
}

fn stop(o: &mut String, s: Stop) {
    let kind = match s { Stop::Bytes(n) => format!("b{n}"), Stop::Lines(n) => format!("l{n}"), Stop::ReadError(_) => "e".into() };
    write!(o, " stop {kind} {}", s.amount()).unwrap();
}

fn start(o: &mut String, arg: &str) {
    let (path, at) = cli::split_target(arg);
    quoted(o, path.to_str().unwrap());
    match at {
        Some(cli::Start::Line(n)) => write!(o, "l{n}").unwrap(),
        Some(cli::Start::Fragment(f)) => { o.push('#'); quoted(o, &f) }
        None => {}
    }
}

const FLAGS: [&str; 6] = ["--plain", "--render", "--tasks", "--tutorial", "--no-mouse", "--no-diff"];

pub fn said(src: &str) -> String {
    let mut o = String::new();
    let doc = Document::parse(src);
    let mut dice = Dice(src.len() as u64 * 0x9e37_79b9 + 99);
    for _ in 0..3 {
        let width = if dice.roll(2) == 0 { dice.roll(50) } else { dice.roll(200) } as u16;
        quoted(&mut o, &plain::render(&doc, width));
        quoted(&mut o, &ansi::render_for(&doc, width, true, Some(Path::new("/nowhere/at/all.md"))));
        o.push('\n');
    }
    quoted(&mut o, &plain::task_report(&doc));
    for link in doc.links.iter().take(20) {
        quoted(&mut o, &ansi::osc8_target(link));
        quoted(&mut o, &ansi::osc8_local(Path::new("/nowhere/at/all.md"), link));
    }
    o.push('\n');
    for _ in 0..12 {
        let text = some(src, 60, &mut dice);
        quoted(&mut o, &plain::clean_text(text));
        quoted(&mut o, &plain::shown_name(text));
        quoted(&mut o, &format!("{text:?}"));
        let name = spoiled(text, &mut dice);
        let name = Path::new(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(&name));
        quoted(&mut o, &plain::shown(name));
        quoted(&mut o, &ansi::osc8_file_uri(&Path::new("/x").join(name)));
        let (a, b) = (some(src, 9, &mut dice), some(src, 9, &mut dice));
        write!(o, " {}", cli::distance(a, b)).unwrap();
        // A flag with a few letters changed.
        let flag = FLAGS[dice.roll(6) as usize];
        let typed = format!("{}{}{}", &flag[..dice.roll(flag.len() as u64) as usize], some(a, 2, &mut dice), &flag[dice.roll(flag.len() as u64) as usize..]);
        quoted(&mut o, cli::suggest_flag(&typed, &FLAGS).unwrap_or(""));
        let arg = match dice.roll(5) {
            0 => format!("/etc/passwd:{}", dice.roll(90)),
            1 => format!("/etc/passwd#{a}"),
            2 => format!("/etc/passwd:{}:{b}", dice.roll(90)),
            3 => format!("/etc/passwd#L{}{b}", dice.roll(90)),
            _ => a.to_owned(),
        };
        if !arg.contains('\0') { start(&mut o, &arg) }
        let pasted = match dice.roll(4) {
            0 => "'/etc/passwd'".to_owned(),
            1 => format!("  /etc/pass\\wd{b}"),
            2 => format!("file:///etc/passwd{a}"),
            _ => format!("{a}/etc/passwd{b}"),
        };
        if !pasted.contains('\0') { quoted(&mut o, &cli::pasted_path(&pasted, Path::new("/etc")).unwrap_or_default()) }
        o.push('\n');
    }
    for _ in 0..6 {
        let data = spoiled(some(src, 400, &mut dice), &mut dice);
        let limits = Limits { bytes: 1 + dice.roll(300) as usize, lines: 1 + dice.roll(12) as usize };
        let pieces = || Pieces { data: &data, size: 0, fails: false };
        let (size, fails) = (1 + dice.roll(if dice.0 % 2 == 0 { 6 } else { 200 }) as usize, dice.roll(3) == 0);
        pump(Pieces { size, fails, ..pieces() }, limits, |c| {
            match c { Chunk::Text(t) => quoted(&mut o, &t), Chunk::Stopped(s) => stop(&mut o, s) }
            true
        });
        match read_capped(Pieces { size, fails, ..pieces() }, limits) {
            Ok((b, s)) => {
                write!(o, " {}", b.len()).unwrap();
                quoted(&mut o, &String::from_utf8_lossy(&b));
                if let Some(s) = s { stop(&mut o, s) }
            }
            Err(_) => o.push_str(" failed"),
        }
        o.push('\n');
    }
    o
}
