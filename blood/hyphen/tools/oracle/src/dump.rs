
pub mod dump {
    use super::*;
    pub const NAMES: [&str; 10] = ["en","de","fr","es","it","pt","nl","da","nb","pl"];
    fn lang(n: &str) -> Hyphenation { Hyphenation::LANGUAGES[NAMES.iter().position(|x| *x == n).unwrap()] }
    /// stdin: `lang\tword`. stdout: `word_in range|divisions(l:b,..)|division(5)|points`.
    pub fn words(input: &str) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for line in input.split_terminator('\n') {
            let (l, w) = line.split_once('\t').unwrap();
            let l = lang(l);
            match word_in(l, w) { Some(r) => write!(out, "{}-{}", r.start, r.end).unwrap(), None => out.push('x') }
            out.push('|');
            for (i, b) in divisions(l, w) { write!(out, "{i}:{b},").unwrap(); }
            out.push('|');
            if let Some(b) = division(l, w, 5) { write!(out, "{b}").unwrap(); }
            out.push('|');
            for b in division_points(l, w) { write!(out, "{b},").unwrap(); }
            out.push('\n');
        }
        out
    }
    /// Every scalar at letter 0 and 1 of every language, as runs of equal answers.
    pub fn letters() -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for (l, n) in Hyphenation::LANGUAGES.into_iter().zip(NAMES) {
            let p = l.patterns().unwrap();
            for i in 0..2 {
                write!(out, "{n} {i}").unwrap();
                for c in '\0'..=char::MAX { if p.letter(i, c) { write!(out, " {:x}", c as u32).unwrap(); } }
                out.push('\n');
            }
        }
        out.push_str("alphabetic");
        let mut was = false;
        for u in 0..=0x110000u32 {
            let is = char::from_u32(u).is_some_and(char::is_alphabetic);
            if is != was { write!(out, " {u:x}").unwrap(); was = is; }
        }
        out.push_str("\nfold");
        for c in '\0'..=char::MAX { let l = lowercase(c); if l != Some(c) { write!(out, " {:x}:{:x}", c as u32, l.map_or(0, |l| l as u32)).unwrap(); } }
        out.push('\n');
        out
    }
    pub fn tag(value: &str) -> &'static str { name(Hyphenation::from_tag(value)) }
    fn name(h: Option<Hyphenation>) -> &'static str {
        match h { None => "none", Some(Hyphenation::Off) => "off", Some(l) => NAMES[Hyphenation::LANGUAGES.iter().position(|x| *x == l).unwrap()] }
    }
    /// Inputs and answers of `hyphenation_for`, escaped, a record per document.
    pub fn document(src: &str) -> (String, String) {
        use std::fmt::Write;
        let doc = Document::parse(src);
        let mut i = String::new();
        if let Some(node) = doc.layout_order.first().map(|id| &doc.nodes[id.get()])
            && let NodeKind::Metadata { format, .. } = node.kind {
            for line in doc.text[node.doc.start as usize..node.doc.end as usize].lines() {
                if let Some(m) = crate::document::meta_split(line, format) {
                    writeln!(i, "K\t{}\t{}", esc(&line[..m.key_end]), esc(&line[m.value..])).unwrap();
                }
            }
        }
        for id in &*doc.layout_order {
            let node = &doc.nodes[id.get()];
            if !divisible_kind(&node.kind) { continue; }
            write!(i, "B\t{}\t", esc(&doc.text[node.doc.start as usize..node.doc.end as usize])).unwrap();
            for s in node.inlines.iter().filter(|i| i.style.contains(Style::CODE) || i.style.contains(Style::MATH)) {
                write!(i, "{}-{},", s.doc.start - node.doc.start, s.doc.end - node.doc.start).unwrap();
            }
            i.push('\n');
        }
        i.push_str("E\n");
        let (h, w, f) = english_share(&doc);
        (i, format!("{h} {w} {f} {} {} {}\n", reads_as_english(&doc), name(declared(&doc)), name(Some(hyphenation_for(&doc)))))
    }
    fn esc(s: &str) -> String { s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('\r', "\\r") }
    pub fn builds() {
        for (l, n) in Hyphenation::LANGUAGES.into_iter().zip(NAMES) {
            let p = l.patterns().unwrap();
            let mut best = u128::MAX; let mut first = 0;
            for k in 0..20 { let a = std::time::Instant::now(); let t = Trie::build(p.pat, p.hyp); let e = a.elapsed().as_nanos(); if k == 0 { first = e } best = best.min(e); std::hint::black_box(&t); }
            eprintln!("{n} first {first} best {best}");
        }
    }
    pub fn alphabets() { for (l, n) in Hyphenation::LANGUAGES.into_iter().zip(NAMES) { eprintln!("{n} nodes {} alphabet {}", l.patterns().unwrap().trie.nodes.len(), l.patterns().unwrap().trie.alphabet.iter().collect::<String>()); } }
}
