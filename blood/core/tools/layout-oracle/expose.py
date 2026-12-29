"""Opens a scratch copy of carrel-core to the dumper: expose.py COPY.

`layout` gains a public door to its private functions, and `hyphen` records
every question the layout asks it, so the Blood side can be given the same
answers without a hyphenation module of its own. No answer is changed.
"""
import sys
from pathlib import Path

root = Path(sys.argv[1])


def edit(path, changes, tail):
    text = path.read_text()
    for old, new in changes:
        if text.count(old) != 1:
            sys.exit(f"{path}: expected one {old!r}")
        text = text.replace(old, new)
    path.write_text(text + tail)


edit(root / "Cargo.toml", [('"crates/carrel-state", "crates/carrel"', '"dump"')], "")
src = root / "crates/carrel-core/src"
edit(
    src / "hyphen/mod.rs",
    [
        ("pub(crate) fn word_in(", "fn word_in_("),
        ("pub(crate) fn divisions(", "fn divisions_("),
    ],
    """
type Asked<T> = std::sync::Mutex<std::collections::BTreeMap<(u8, String), T>>;
pub static WORDS: Asked<Option<Range<usize>>> = Asked::new(std::collections::BTreeMap::new());
pub static POINTS: Asked<Vec<(usize, usize)>> = Asked::new(std::collections::BTreeMap::new());
pub(crate) fn word_in(language: Hyphenation, content: &str) -> Option<Range<usize>> {
    let r = word_in_(language, content);
    WORDS.lock().unwrap().insert((language as u8, content.to_string()), r.clone());
    r
}
pub(crate) fn divisions(language: Hyphenation, word: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let v: Vec<_> = divisions_(language, word).collect();
    POINTS.lock().unwrap().insert((language as u8, word.to_string()), v.clone());
    v.into_iter()
}
""",
)
edit(
    src / "layout/mod.rs",
    [],
    """
pub mod oracle {
    use super::*;
    pub fn opportunities(t: &str) -> Vec<(usize, bool)> {
        units::break_opportunities(t)
            .map(|(p, o)| (p, o == unicode_linebreak::BreakOpportunity::Mandatory))
            .collect()
    }
    pub fn chunks(t: &str) -> Vec<u32> {
        chunk_starts(t)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn rows(
        text: &str, division: Division, code: bool, soft: Hyphenation, inlines: &[Inline],
        indent: u16, meta: Option<u16>, base: u32, width: u16, mut sink: impl FnMut(Row),
    ) -> u32 {
        let at = Slice {
            doc_base: base, block: BlockIdx(0), width, indent, code,
            meta: meta.map(|v| (v, crate::document::MetaFormat::Yaml)),
            soft: (soft != Hyphenation::Off).then_some((soft, inlines)), division,
        };
        wrap_slice(text, &at, &cluster_width, &mut true, &mut sink)
    }
}
""",
)
