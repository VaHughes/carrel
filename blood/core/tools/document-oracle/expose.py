"""Opens a scratch copy of carrel-core to the dumper: expose.py COPY.

Adds public doors to private functions of document.rs. No answer is changed.
"""
import sys
from pathlib import Path

root = Path(sys.argv[1])
manifest = root / "Cargo.toml"
text = manifest.read_text()
members = '"crates/carrel-state", "crates/carrel"'
if text.count(members) != 1:
    sys.exit("Cargo.toml: the members moved")
manifest.write_text(text.replace(members, '"dump"'))

path = root / "crates/carrel-core/src/document.rs"
text = path.read_text()
path.write_text(text + """
impl Document {
    pub fn o_prov(&self) -> &[Prov] { &self.prov }
    pub fn o_wiki(&self) -> &[bool] { &self.wiki }
    pub fn o_foot(&self) -> &[Range<u32>] { &self.footnote_spans }
}
pub fn o_refs(s: &str) -> Vec<usize> { reference_definitions(s) }
pub fn o_math(s: &str) -> Option<String> { inline_math_rendered(s) }
""")
