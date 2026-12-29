use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::time::Instant;

use carrel::action::Where;
use carrel::layout::{Layout, clipped_row, head_text, panel_size, setting_lines, table_columns, tail_text, wrap_ui_text};
use carrel::view::{ViewState, anchor_block, row_anchor, row_of};
use carrel_core::{Affinity, BlockIdx, Division, Document, Hyphenation, NodeKind, Row, RowKind};

use crate::{Dice, quoted};

fn row(o: &mut String, r: &Row) {
    write!(o, " {}-{}i{}", r.doc.start, r.doc.end, r.indent).unwrap();
    match r.kind {
        RowKind::Decoration => o.push('d'),
        RowKind::Text { first_in_block, continued, hyphen, split } => {
            for (on, c) in [(first_in_block, 'f'), (continued, 'c'), (hyphen, 'h'), (split, 's')] {
                if on { o.push(c) }
            }
        }
    }
}

/// A layout of a kind the dice choose, its description before it.
fn some_layout(o: &mut String, doc: &Document, dice: &mut Dice) -> Layout {
    let width = if dice.roll(2) == 0 { 1 + dice.roll(40) } else { 1 + dice.roll(200) } as u16;
    let language = match dice.roll(3) { 0 => Hyphenation::Off, 1 => carrel_core::hyphenation_for(doc), _ => Hyphenation::English };
    if dice.roll(5) == 0 {
        let k = dice.roll(3);
        let division = [Division::Fill, Division::Overwide, Division::Never][k as usize];
        writeln!(o, "linear {width} {k}").unwrap();
        return Layout::linear(doc, width, language, division);
    }
    let measure = if dice.roll(2) == 0 { width } else { width.min(10 + dice.roll(90) as u16) };
    let wrap = dice.roll(3) == 0;
    let mut hidden = HashSet::new();
    if dice.roll(3) == 0 {
        for i in 0..doc.block_count() { if dice.roll(4) == 0 { hidden.insert(BlockIdx(i as u32)); } }
    }
    let mut drawn = HashMap::new();
    if dice.roll(2) == 0 {
        for i in 0..doc.block_count() {
            let b = BlockIdx(i as u32);
            if matches!(doc.node_for_block(b).kind, NodeKind::Image { .. } | NodeKind::CodeBlock { .. } | NodeKind::Math) && dice.roll(2) == 0 {
                drawn.insert(b, dice.roll(40) as u32);
            }
        }
    }
    writeln!(o, "page {width} {measure} {} hidden {} drawn {}", u8::from(wrap), hidden.len(), drawn.len()).unwrap();
    Layout::with_hidden(doc, width, measure, drawn, wrap, &hidden, language)
}

fn view(o: &mut String, v: &ViewState) {
    write!(o, "{}{}{} ", v.anchor, if v.affinity == Affinity::Left { 'l' } else { 'r' }, v.scroll_row).unwrap();
}

pub fn said(src: &str) -> String {
    let mut o = String::new();
    let doc = Document::parse(src);
    let mut dice = Dice(src.len() as u64 * 0x9e37_79b9 + 77);
    let mut v = ViewState::new();
    let n = doc.block_count();
    let mut rows = Vec::new();
    for _ in 0..6 {
        let l = some_layout(&mut o, &doc, &mut dice);
        for i in 0..n {
            let b = BlockIdx(i as u32);
            write!(o, "{} {} {}:", l.row_start(b), l.height(b), l.content_height(&doc, b)).unwrap();
            // A folded block has no rows, and nobody asks for them.
            if l.height(b) == 0 { o.push('\n'); continue }
            l.rows_for(&doc, b, &mut rows);
            for r in &rows { row(&mut o, r) }
            o.push('\n');
            if matches!(doc.node_for_block(b).kind, NodeKind::Table { .. }) {
                for r in &rows {
                    let c = clipped_row(&doc, r, dice.roll(60) as u32, dice.roll(90) as u16);
                    row(&mut o, &c);
                }
                writeln!(o, " w{}", table_columns(doc.block_text(b))).unwrap();
            }
        }
        let total = l.total_rows();
        writeln!(o, "total {total} {} b{}", l.max_scroll(dice.roll(60) as u16), l.block_at_row(dice.roll(u64::from(total) + 3) as u32).0).unwrap();
        for _ in 0..12 {
            if n == 0 { break }
            let at = dice.roll(doc.text.len() as u64 + 2) as u32;
            let b = anchor_block(&doc, at);
            write!(o, "@{at} b{}", b.0).unwrap();
            for aff in [Affinity::Left, Affinity::Right] {
                write!(o, " {} {}", l.visual_row_of(&doc, b, at, aff), row_of(&doc, &l, at, aff)).unwrap();
            }
            let at = dice.roll(u64::from(total) + 2) as u32;
            match row_anchor(&doc, &l, at) { Some(a) => write!(o, " #{at} {a}").unwrap(), None => write!(o, " #{at} -").unwrap() }
            let b = BlockIdx(dice.roll(n as u64) as u32);
            if l.height(b) > 0 {
                let from = dice.roll(u64::from(l.height(b))) as u32;
                let base = l.rows_window(&doc, b, from, 1 + dice.roll(50) as u32, &mut rows);
                write!(o, " window {} {from} {base} {}", b.0, rows.len()).unwrap();
                if let Some(r) = rows.get((from - base) as usize) { row(&mut o, r) }
            }
            o.push('\n');
        }
        // The place the last layout left, brought here, then moved about.
        let h = 1 + dice.roll(60) as u16;
        v.restore(&doc, &l, h);
        view(&mut o, &v);
        for _ in 0..8 {
            let k = dice.roll(5);
            if k == 0 { v.scroll_to(&doc, &l, dice.roll(u64::from(total) + 5) as u32, h) }
            if k == 1 { v.scroll_by(&doc, &l, dice.roll(41) as i32 - 20, h) }
            if k == 2 && n > 0 {
                let byte = dice.roll(doc.text.len() as u64 + 1) as u32;
                let place = [Where::Top, Where::Middle, Where::Bottom][dice.roll(3) as usize];
                v.reveal(&doc, &l, byte, h, place);
            }
            if k == 3 { v.restore(&doc, &l, h) }
            if k == 4 { v.set_anchor(dice.roll(doc.text.len() as u64 + 1) as u32) }
            view(&mut o, &v);
        }
        o.push('\n');
    }
    for i in 0..n.min(12) {
        let text = doc.block_text(BlockIdx(i as u32));
        let mut end = text.len().min(300);
        while !text.is_char_boundary(end) { end -= 1 }
        let (text, w) = (&text[..end], dice.roll(60) as u16);
        for line in wrap_ui_text(text, w) { quoted(&mut o, &line) }
        o.push('/');
        quoted(&mut o, &tail_text(text, w));
        quoted(&mut o, &head_text(text, w));
        let row = carrel::app::SettingsRow { label: "Text width", value: text.to_string(), key: carrel::app::Setting::TextWidth };
        for line in setting_lines(&row, w) { quoted(&mut o, &line) }
        let p = panel_size(dice.roll(130) as u16, dice.roll(40) as u16, dice.roll(100) as u16, dice.roll(50) as u16);
        writeln!(o, " {} {}", p.0, p.1).unwrap();
    }
    o
}

/// The height pass alone, at a few widths, then what a resize costs.
pub fn time(src: &str) {
    let doc = Document::parse(src);
    println!("{} bytes, {} blocks", src.len(), doc.block_count());
    for (name, w, m, h) in [("80", 80u16, 80u16, Hyphenation::Off), ("200/90", 200, 90, Hyphenation::Off), ("40 en", 40, 40, Hyphenation::English)] {
        let mut best = u128::MAX;
        let mut rows = 0;
        for _ in 0..15 {
            let t = Instant::now();
            let l = Layout::with_hidden(&doc, w, m, HashMap::new(), false, &HashSet::new(), h);
            best = best.min(t.elapsed().as_micros());
            rows = l.total_rows();
        }
        println!("layout {name}: {best} us, {rows} rows");
    }
    let l = Layout::new(&doc, 80);
    let narrow = Layout::new(&doc, 60);
    let mut v = ViewState::new();
    let mut best = u128::MAX;
    for _ in 0..15 {
        v.scroll_to(&doc, &l, l.total_rows() / 2, 40);
        let t = Instant::now();
        v.restore(&doc, &narrow, 40);
        best = best.min(t.elapsed().as_nanos());
    }
    println!("restore: {best} ns");
    let mut rows = Vec::new();
    best = u128::MAX;
    for _ in 0..15 {
        let t = Instant::now();
        let mut at = l.total_rows() / 2;
        for _ in 0..50 {
            let b = l.block_at_row(at);
            l.rows_window(&doc, b, at - l.row_start(b), 50, &mut rows);
            at = l.row_start(b) + l.height(b);
        }
        best = best.min(t.elapsed().as_nanos());
    }
    println!("rows of 50 blocks: {best} ns");
}
