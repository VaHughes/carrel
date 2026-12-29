//! Writes out what the Rust document says, for run.sh to compare with
//! core/src/describe_tests.blood, which explains the lines.
//! `dump MODE ARCHIVE` prints a hash for each case; `dump MODE ARCHIVE N` prints
//! case N in full; `dump time FILE` measures; `dump scalars` searches for every
//! character there is.
use carrel_core::*;
use carrel_core::document::*;
use std::fmt::Write as _;
use std::io::Write as _;

fn cases(data: &[u8]) -> Vec<&str> {
    let mut v = vec![]; let mut i = 0;
    while i < data.len() {
        let n = u32::from_le_bytes(data[i..i+4].try_into().unwrap()) as usize;
        v.push(std::str::from_utf8(&data[i+8..i+8+n]).unwrap());
        i += 8 + n;
    }
    v
}
fn q(o: &mut String, s: &str) {
    o.push('"');
    for b in s.bytes() {
        if (0x20..0x7f).contains(&b) && b != b'"' && b != b'\\' { o.push(b as char) } else { write!(o, "\\x{b:02x}").unwrap() }
    }
    o.push('"');
}
fn r(o: &mut String, r: &std::ops::Range<u32>) { write!(o, " {}-{}", r.start, r.end).unwrap() }
fn alert(a: AlertKind) -> u32 { match a { AlertKind::Note=>0, AlertKind::Tip=>1, AlertKind::Important=>2, AlertKind::Warning=>3, AlertKind::Caution=>4 } }
fn doc(o: &mut String, src: &str) -> Document {
    let d = Document::parse(src);
    o.push_str("T "); q(o, &d.text); o.push('\n');
    for (i, n) in d.nodes.iter().enumerate() {
        write!(o, "N {}", n.id.0).unwrap();
        assert!(n.parent.is_none() && n.children == (0..0) && d.layout_order[i] == n.id);
        match &n.kind {
            NodeKind::Root | NodeKind::List{..} | NodeKind::BlockQuote => o.push_str(" container"),
            NodeKind::Item => o.push_str(" item"), NodeKind::Paragraph => o.push_str(" par"),
            NodeKind::Heading{level} => write!(o, " h{level}").unwrap(),
            NodeKind::CodeBlock{lang} => { o.push_str(" code"); if let Some(l)=lang { o.push(' '); q(o,l) } }
            NodeKind::AlertLabel{kind} => write!(o, " alert{}", alert(*kind)).unwrap(),
            NodeKind::Table{cols,cell_starts} => { o.push_str(" table"); for c in cols.iter() { write!(o, " {c}").unwrap() } o.push_str(" /"); for c in cell_starts.iter() { write!(o, " {c}").unwrap() } }
            NodeKind::Math => o.push_str(" math"), NodeKind::DefTerm => o.push_str(" term"), NodeKind::DefDetails => o.push_str(" def"),
            NodeKind::Metadata{value_col,format} => write!(o, " meta {value_col} {}", if *format==MetaFormat::Yaml {"y"} else {"t"}).unwrap(),
            NodeKind::Image{url} => { o.push_str(" image "); q(o,url) }
            NodeKind::Rule => o.push_str(" rule"),
        }
        r(o,&n.doc); r(o,&n.src); write!(o, " i{} d{} b{}", n.indent, n.quote_depth, n.block.unwrap().0).unwrap();
        if let Some(a) = n.alert { write!(o, " a{}", alert(a)).unwrap() }
        for c in n.quote_cols.iter() { write!(o, " c{c}").unwrap() }
        if let Some(p) = &n.prefix {
            o.push_str(" p"); q(o,&p.text); write!(o, " {}", p.width).unwrap();
            match p.marker { Marker::Bullet => o.push_str(" *"), Marker::Ordered(k) => write!(o, " #{k}").unwrap() }
            match p.task { None => (), Some(t) => o.push_str(if t {" yes"} else {" no"}) }
        }
        for x in n.inlines.iter() { r(o,&x.doc); write!(o, ":{}", x.style.0).unwrap(); if let Some(l)=x.link { write!(o, ":{}", l.0).unwrap() } }
        o.push('\n');
    }
    for (i,l) in d.links.iter().enumerate() { o.push_str("L "); q(o,l); o.push_str(if d.o_wiki()[i] {" w\n"} else {"\n"}) }
    for p in d.o_prov() { o.push('P'); r(o,&p.doc); r(o,&p.src); o.push_str(match p.kind { ProvKind::Verbatim=>" v\n", ProvKind::Substituted=>" s\n", ProvKind::Synthetic=>" -\n" }) }
    for x in d.details.iter() { o.push('D'); r(o,&x.summary); write!(o, " {}\n", x.end).unwrap() }
    for x in d.anchors.iter() { o.push_str("A "); q(o,&x.0); write!(o, " {}\n", x.1).unwrap() }
    for x in d.o_foot() { o.push('F'); r(o,x); o.push('\n') }
    for x in d.tags.iter() { o.push('G'); r(o,x); o.push(' '); q(o, d.tag_name(x)); o.push('\n') }
    let slugs = d.heading_slugs();
    for (id,s) in &slugs { write!(o, "S {} ", id.0).unwrap(); q(o,s); o.push('\n') }
    for (id,e) in d.section_ends() { write!(o, "E {} {}\n", id.0, e).unwrap(); }
    for (n,at) in d.footnote_refs() { o.push_str("R "); q(o,&n); write!(o, " {at}\n").unwrap() }
    for (n,at) in d.footnote_defs() { o.push_str("Q "); q(o,&n); write!(o, " {at}").unwrap(); if let Some(x)=d.footnote_def_range(at) { r(o,&x) } o.push('\n') }
    for t in d.tasks() { write!(o, "K {} {}\n", if t.done {1} else {0}, t.at).unwrap() }
    match frontmatter(src) { None => (), Some(f) => write!(o, "Y {} {}-{} {}\n", if f.format==MetaFormat::Yaml {"y"} else {"t"}, f.body.start, f.body.end, f.end).unwrap() }
    for x in o_refs(src) { write!(o, "B {x}\n").unwrap() }
    if let Some(m) = o_math(src) { o.push_str("M "); q(o,&m); o.push('\n') }
    if src.len() <= 400 {
        for a in 0..=d.text.len() as u32 + 1 {
            write!(o, "@{} {} {} {}", a, d.to_src(DocByte(a)).0, d.line_of(DocByte(a)), d.block_at_doc(DocByte(a)).0).unwrap();
            if let Some(t) = d.tag_at(a) { o.push(' '); q(o,t) }
            for n in d.section_path(a) { write!(o, " s{}", n.0).unwrap() }
            for t in d.tags_in(a..a+3) { r(o,t) }
            for len in [1u32, 7] { match d.copy_text(a..a+len) { None => o.push_str(" -"), Some(t) => { o.push(' '); q(o,&t) } } }
            o.push('\n');
        }
        for a in 0..=src.len() as u32 + 1 { write!(o, "< {}\n", d.to_doc(SrcByte(a)).0).unwrap() }
        for l in 0..=line_endings(src.as_bytes()) + 3 { write!(o, "# {}\n", d.line_start(l).0).unwrap() }
        for n in d.nodes.iter() { o.push_str("C "); q(o,&d.copy_text(n.doc.clone()).unwrap()); o.push('\n') }
        for (id,s) in &slugs { write!(o, "f {:?} {} {}\n", d.fragment_target(s), d.fragment_for(*id).unwrap(), d.section_end(*id)).unwrap() }
        for a in d.anchors.iter() { write!(o, "f {:?}\n", d.fragment_target(&a.0)).unwrap() }
    }
    d
}
fn rows(o: &mut String, src: &str) {
    use carrel_core::{layout::{self, *}, hyphen::Hyphenation};
    let d = Document::parse(src);
    let own = hyphenation_for(&d);
    write!(o, "Hyphenation.{own:?}\n").unwrap();
    let wd = |g: &str| layout::cluster_width(g);
    for b in 0..d.block_count() as u32 {
        let b = BlockIdx(b);
        write!(o, "#{} {:?}\n", layout::chunk_count(&d, b), layout::chunk_offsets(&d, b)).unwrap();
        for w in [1u16, 7, 20, 45, 80] { for (h, v) in [(Hyphenation::Off, Division::Fill), (own, Division::Fill), (Hyphenation::English, Division::Fill), (Hyphenation::German, Division::Overwide), (Hyphenation::Off, Division::Never)] {
            let n = layout::wrap_divided(&d, b, w, &wd, h, v, |r| row(o, &r));
            write!(o, "={n}\n").unwrap();
        } }
        let n = d.node_for_block(b);
        for w in [5u16, 24] {
            let mut first = true;
            let mut a = n.doc.start; let mut e = n.doc.end;
            while !d.text.is_char_boundary((a + (n.doc.end - n.doc.start) / 4) as usize) { a += 1 }
            a += (n.doc.end - n.doc.start) / 4;
            while !d.text.is_char_boundary((e - (n.doc.end - n.doc.start) / 5) as usize) { e -= 1 }
            e -= (n.doc.end - n.doc.start) / 5;
            if a > e { continue }
            let k = layout::wrap_range(&d, b, a..e, w, 2, &wd, &mut first, |r| row(o, &r));
            write!(o, "~{k} {first}\n").unwrap();
        }
    }
}
fn row(o: &mut String, r: &carrel_core::layout::Row) {
    let carrel_core::layout::RowKind::Text { first_in_block, continued, hyphen, split } = r.kind else { unreachable!() };
    write!(o, "{}-{}@{}", r.doc.start, r.doc.end, r.indent).unwrap();
    for (b, s) in [(first_in_block, "f"), (continued, "c"), (hyphen, "h"), (split, "m")] { if b { o.push_str(s) } }
    o.push(' ');
}
fn needles(t: &str) -> Vec<String> {
    let mut v: Vec<String> = ["'", "\"", "...", "--", "---", "-", "e t", "\u{ad}", "a\u{ad}", " \u{ad} e", "....", "-----", "“’", "i\u{ad}n g"].map(String::from).to_vec();
    let at: Vec<usize> = t.char_indices().map(|x| x.0).chain([t.len()]).collect();
    let n = at.len() as u64;
    let mut h = fnv(&t[..at[at.len().min(200) - 1]]);
    for _ in 0..12 {
        h = h.wrapping_mul(0x5851f42d4c957f2d).wrapping_add(0x14057b7ef767814f);
        let a = (h >> 33) % n; h = h.wrapping_mul(0x5851f42d4c957f2d).wrapping_add(0x14057b7ef767814f);
        let b = (a + 1 + (h >> 33) % 12).min(n - 1);
        if a >= b { continue }
        let s = &t[at[a as usize]..at[b as usize]];
        v.push(s.to_string());
        v.push(s.to_ascii_lowercase());
        v.push(s.replace('’', "'").replace('‘', "'").replace('“', "\"").replace('”', "\"").replace('…', "...").replace('—', "---").replace('–', "--"));
    }
    v
}
fn tokens(o: &mut String, src: &str) {
    let d = Document::parse(src);
    for b in 0..d.block_count() as u32 {
        for t in d.tokens(BlockIdx(b)) { write!(o, "{:?}:{}-{} ", t.kind, t.doc.start, t.doc.end).unwrap() }
        o.push('\n');
    }
}
fn find(o: &mut String, src: &str) {
    let d = Document::parse(src);
    for n in needles(&d.text) { for f in [true, false] {
        q(o, &n); for r_ in &search(&d, &n, f).ranges { r(o, r_) }
        o.push('\n');
    } }
}
/// For each needle character that folds or is odd, what it finds among all
/// characters; then every character against `\s+` and smart case.
fn scalars() {
    let mut all = String::new(); let mut spaced = String::new();
    for c in (0..0x110000u32).filter_map(char::from_u32) { if !carrel_core::hidden::is_hidden(c) { all.push(c); } spaced.push('a'); spaced.push(c); spaced.push('b'); spaced.push('|'); }
    let out = |n: &str, m: Option<Regex>, h: &str| { print!("{n}"); if let Some(m) = m { for x in m.find_iter(h).filter(|x| !x.is_empty()) { print!(" {}-{}", x.start(), x.end()) } } println!() };
    out("ws", content_pattern("a b", true), &spaced);
    for c in (0..0x110000u32).filter_map(char::from_u32) {
        let s = c.to_string();
        let mut hay = String::from("\u{1}");
        hay.push(c); hay.push('\u{1}');
        for x in c.to_lowercase().chain(c.to_uppercase()) { hay.push(x); hay.push('\u{1}'); }
        // Among everything, only for those with a case of any kind.
        let m = content_pattern(&s, false);
        if c.to_lowercase().next() != Some(c) || c.to_uppercase().next() != Some(c) || m.as_ref().is_some_and(|m| m.find_iter(&hay).count() > hay.matches(c).count()) { out(&format!("{:x}*", c as u32), m, &all) }
        else { out(&format!("{:x}", c as u32), m, &hay) }
    }
}
fn fnv(s: &str) -> u64 { let mut h = 0xcbf29ce484222325u64; for b in s.bytes() { h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3) } h }
fn one(mode: &str, s: &str) -> Option<String> {
    std::panic::catch_unwind(|| {
        let mut o = String::new();
        match mode { "doc" => { doc(&mut o, s); } "find" => find(&mut o, s), "tokens" => tokens(&mut o, s), "rows" => rows(&mut o, s), "mdoc" => { doc(&mut o, &to_markdown(s)); } "md" => { o = format!("{} {}", looks_like_diff(s), to_markdown(s)); } _ => panic!() }
        o
    }).ok()
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "scalars" { return scalars() }
    std::panic::set_hook(Box::new(|_| {}));
    let data = std::fs::read(&a[2]).unwrap();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    if a[1] == "time" {
        let s = std::str::from_utf8(&data).unwrap();
        for _ in 0..3 { let t = std::time::Instant::now(); let d = Document::parse(s); writeln!(out, "parse {:.4} blocks {}", t.elapsed().as_secs_f64(), d.nodes.len()).unwrap(); }
        let d = Document::parse(s);
        for _ in 0..3 { let t = std::time::Instant::now(); let mut n = 0u64; for b in 0..d.block_count() as u32 { n += u64::from(layout::wrap_with(&d, BlockIdx(b), 80, &|g: &str| layout::cluster_width(g), hyphen::Hyphenation::Off, |_| ())); } writeln!(out, "wrap {:.4} rows {n}", t.elapsed().as_secs_f64()).unwrap(); }
        for _ in 0..3 { let t = std::time::Instant::now(); let mut n = 0u64; for b in 0..d.block_count() as u32 { n += u64::from(layout::wrap_with(&d, BlockIdx(b), 40, &|g: &str| layout::cluster_width(g), hyphen::Hyphenation::English, |_| ())); } writeln!(out, "wrap40en {:.4} rows {n}", t.elapsed().as_secs_f64()).unwrap(); }
        for n in ["t", "the", "The", "the reader", "don't", "zzzzq"] { for _ in 0..2 { let t = std::time::Instant::now(); let k = search(&d, n, true).len(); writeln!(out, "find {n} {:.0}us {k}", t.elapsed().as_secs_f64() * 1e6).unwrap(); } }
        return;
    }
    // MODE ARCHIVE [N]: a hash per case, or case N in full.
    let v = cases(&data);
    if let Some(n) = a.get(3) { let n: usize = n.parse().unwrap(); eprintln!("{:?}", v[n]); write!(out, "{}", one(&a[1], v[n]).unwrap_or("panic\n".into())).unwrap(); return }
    for s in v { match one(&a[1], s) { Some(o) => writeln!(out, "{:x}", fnv(&o)).unwrap(), None => writeln!(out, "panic").unwrap() } }
}
