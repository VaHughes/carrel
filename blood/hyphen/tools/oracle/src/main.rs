#![allow(dead_code)]
mod document { pub use carrel_core::document::*; }
mod hyphen;
use hyphen::dump;
use std::io::Read;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut input = String::new();
    match a[0].as_str() {
        "words" => {
            std::io::stdin().read_to_string(&mut input).unwrap();
            for l in dump::NAMES { dump::words(&format!("{l}\tabcdef\n")); }
            let t = std::time::Instant::now();
            let out = dump::words(&input);
            eprintln!("{} ns for {} lines", t.elapsed().as_nanos(), input.lines().count());
            print!("{out}");
        }
        "letters" => print!("{}", dump::letters()),
        "tags" => { std::io::stdin().read_to_string(&mut input).unwrap(); for l in input.split_terminator('\n') { println!("{}", dump::tag(l)); } }
        "docs" => {
            let (mut i, mut o) = (String::new(), String::new());
            for f in std::fs::read_to_string(&a[3]).unwrap().lines() { let Ok(s) = std::fs::read_to_string(f) else { continue }; let (x, y) = dump::document(&s); i += &x; o += &y; }
            std::fs::write(&a[1], i).unwrap(); std::fs::write(&a[2], o).unwrap();
        }
        "builds" => { dump::builds(); dump::alphabets(); }
        _ => panic!(),
    }
}
