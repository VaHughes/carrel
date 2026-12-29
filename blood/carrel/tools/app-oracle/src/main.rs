//! Writes out what the Rust says, for run.sh to compare with the runners in
//! blood/carrel/src/oracle_*_tests.blood, which explain the lines.
//! `appdump MODE ARCHIVE` prints a hash for each case, `appdump MODE ARCHIVE N`
//! case N in full. `appdump keys` prints what keys do, and `appdump time FILE`
//! measures.
mod app;
mod frame;
mod keys;
mod layout;
mod text;

use std::io::Write as _;

/// xorshift64, the same on both sides.
pub struct Dice(pub u64);
impl Dice {
    pub fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}

fn cases(data: &[u8]) -> Vec<&str> {
    let (mut v, mut i) = (vec![], 0);
    while i < data.len() {
        let n = u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
        v.push(std::str::from_utf8(&data[i + 8..i + 8 + n]).unwrap());
        i += 8 + n;
    }
    v
}

pub fn quoted(o: &mut String, s: &str) {
    use std::fmt::Write as _;
    o.push('"');
    for b in s.bytes() {
        if (0x20..0x7f).contains(&b) && b != b'"' && b != b'\\' { o.push(b as char) } else { write!(o, "\\x{b:02x}").unwrap() }
    }
    o.push('"');
}

fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let data = args.get(2).map(|p| std::fs::read(p).unwrap()).unwrap_or_default();
    if args[1] == "time" {
        layout::time(std::str::from_utf8(&data).unwrap());
        return app::time_app(std::str::from_utf8(&data).unwrap());
    }
    if args[1] == "keys" {
        out.write_all(keys::said().as_bytes()).unwrap();
        return;
    }
    let say = match args[1].as_str() {
        "layout" => layout::said,
        "text" => text::said,
        "app" => app::said,
        m => panic!("no mode {m}"),
    };
    let one: Option<usize> = args.get(3).map(|n| n.parse().unwrap());
    // What `~` stands for must not be whoever writes the golden tests.
    // SAFETY: there is one thread.
    unsafe { std::env::set_var("HOME", "/home/me") };
    let telling = one.is_some();
    std::panic::set_hook(Box::new(move |i| if telling { eprintln!("{i}") }));
    for (i, case) in cases(&data).into_iter().enumerate() {
        if one.is_some_and(|n| n != i) { continue }
        let said = std::panic::catch_unwind(|| say(case));
        match (said, one) {
            (Ok(s), Some(_)) => write!(out, "{s}").unwrap(),
            // For each step of a script, to tell which one.
            (Ok(s), None) if args[1] == "app" => {
                let h: Vec<String> = s.split("\n== ").map(|s| format!("{:016x}", hash(s))).collect();
                writeln!(out, "{}", h.join(",")).unwrap();
            }
            (Ok(s), None) => writeln!(out, "{:016x}", hash(&s)).unwrap(),
            (Err(_), _) => writeln!(out, "panic").unwrap(),
        }
    }
}
