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

/// Places in `src`, and where they are in `after`, an edit of it.
fn place(o: &mut String, src: &str, after: &str) {
    use carrel_state::state::Place;
    let (old, new) = (Document::parse(src), Document::parse(after));
    let mut dice = Dice(src.len() as u64);
    for _ in 0..12 {
        let mut at = dice.roll(old.text.len() as u64 + 1) as usize;
        while !old.text.is_char_boundary(at) {
            at -= 1;
        }
        let d = DocByte(at as u32);
        for p in [Place::of(&old, d), Place::kept(&old, d)] {
            let written = p.encode();
            let p = Place::decode(&written).unwrap();
            write!(o, "{written}").unwrap();
            for doc in [&old, &new] {
                write!(o, " {} {} {}", p.resolve(doc).0, p.finds_its_block(doc), p.edited_in_place(doc)).unwrap();
            }
            o.push('\n');
        }
    }
}

/// The tags in `src`, and in all of it read as frontmatter.
fn tags(o: &mut String, src: &str) {
    use carrel_state::tags;
    writeln!(o, "{:?} {}", tags::may_hold_inline_tag(src.as_bytes()), tags::tags_in(src).join(";")).unwrap();
    for format in [carrel_core::MetaFormat::Yaml, carrel_core::MetaFormat::Toml] {
        writeln!(o, "{}", tags::parse_tags(src, format).join(";")).unwrap();
        for (r, t) in tags::spans(src, format) {
            writeln!(o, "{} {} {t} {}", r.start, r.end, tags::key(&t)).unwrap();
        }
    }
}

fn paths(list: &str) -> Vec<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    let data = std::fs::read(list).unwrap();
    data.split(|&b| b == b'\n').filter(|l| !l.is_empty()).map(|l| std::ffi::OsStr::from_bytes(l).into()).collect()
}

fn entries(list: &str) -> Vec<carrel_state::scan::Entry> {
    let when = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
    paths(list).into_iter().map(|path| carrel_state::scan::Entry { mtime: when(&path), path }).collect()
}

fn links(rx: &std::sync::mpsc::Receiver<carrel_state::links::Msg>) {
    use carrel_state::links::Msg;
    for m in rx {
        match m {
            Msg::Found(b, _) => println!("{}\t{}", b.path.display(), b.line),
            Msg::Capped(_) => println!("capped"),
            Msg::Done(_) => println!("done"),
        }
    }
}

/// The modes that read files: `dump MODE LIST ..`, a path to a line.
fn files(a: &[String]) -> bool {
    match a[1].as_str() {
        "titles" => {
            for p in paths(&a[2]) {
                println!("{}", carrel_state::scan::title_of(&p).map_or("none".into(), |t| format!("[{t}]")));
                match carrel_state::scan::read_front(&p, 100) {
                    Some((t, f)) => println!("{} {} {}", f.body.start, f.body.end, t.len()),
                    None => println!("-"),
                }
            }
        }
        "links" => {
            for target in paths(a.get(4).unwrap_or(&a[2])) {
                println!("== {}", target.display());
                links(&carrel_state::links::spawn(entries(&a[2]), target.clone(), 0));
                let near = target.parent().unwrap().to_path_buf();
                links(&carrel_state::links::spawn_under(near, a[3].clone().into(), target, 0).rx);
            }
        }
        "grep" => {
            for needle in &a[4..] {
                for generation in 0..2 {
                    let (mut hits, mut end) = (Vec::new(), None);
                    let rx = carrel_state::grep::spawn(entries(&a[2]), needle.clone(), generation);
                    while let Ok(m) = rx.recv() {
                        match m {
                            carrel_state::grep::Msg::Hit(h, _) => hits.push(h),
                            carrel_state::grep::Msg::Done(_, capped) => end = Some(capped),
                        }
                    }
                    for h in &hits {
                        println!("{} {} {}", h.path.display(), h.count, h.first_line);
                    }
                    println!("{}", carrel_state::grep::render_results(a[3].as_ref(), needle, &hits, end.unwrap()));
                }
            }
        }
        // Without the walk's order, which is the disk's.
        "tagged" => {
            use carrel_state::tags::{self, Msg, Source};
            for source in [Source::Entries(entries(&a[2])), Source::Walk(a[3].clone().into())] {
                let walked = matches!(source, Source::Walk(_));
                let mut index = tags::Index::default();
                let rx = tags::spawn(source, true, 0);
                while let Ok(m) = rx.recv() {
                    match m {
                        Msg::Found(t, _) => {
                            if !walked {
                                println!("{} {}", t.path.display(), t.tags.join(";"));
                            }
                            index.tagged.push(t);
                        }
                        Msg::Done { read, capped, .. } => (index.read, index.capped) = (read, capped),
                    }
                }
                println!("{}", tags::render(a[3].as_ref(), &index));
            }
        }
        // How long a search takes, the views kept and not.
        "time" => {
            for needle in &a[3..] {
                let all = entries(&a[2]);
                for _ in 0..3 {
                    let begun = std::time::Instant::now();
                    let n = carrel_state::grep::spawn(all.clone(), needle.clone(), 0).iter().count();
                    println!("{needle}\t{}\t{}", n - 1, begun.elapsed().as_micros());
                }
            }
            let begun = std::time::Instant::now();
            let n = carrel_state::tags::spawn(carrel_state::tags::Source::Entries(entries(&a[2])), false, 0).iter().count();
            println!("tags\t{}\t{}", n - 1, begun.elapsed().as_micros());
        }
        _ => return false,
    }
    true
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
            "tags" => tags(&mut o, v[i]),
            "kept" => {
                let doc = Document::parse(v[i]);
                for (at, _) in doc.text.char_indices().step_by(3) {
                    writeln!(o, "{}", carrel_state::state::Place::kept(&doc, DocByte(at as u32)).encode()).unwrap();
                }
            }
            "place" => place(&mut o, v[i], v[(i + 1) % v.len()]),
            _ => panic!("no such mode"),
        }
        o
    })
    .ok()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if files(&a) {
        return;
    }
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
