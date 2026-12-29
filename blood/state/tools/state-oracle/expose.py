"""Opens a scratch copy of the crates to the dumper: expose.py COPY.

Adds public doors to private functions. No answer is changed.
"""
import sys
from pathlib import Path

root = Path(sys.argv[1])
manifest = root / "Cargo.toml"
text = manifest.read_text()
members = ', "crates/carrel"]'
if text.count(members) != 1:
    sys.exit("Cargo.toml: the members moved")
manifest.write_text(text.replace(members, ', "dump"]'))


def publish(file, private):
    path = root / "crates/carrel-state/src" / file
    text = path.read_text()
    if text.count(private) != 1:
        sys.exit(f"{file}: {private!r} moved")
    path.write_text(text.replace(private, private.replace("fn ", "pub fn ", 1)))


publish("state.rs", "    fn encode(self) -> String {")
publish("state.rs", "    fn decode(field: &str) -> Option<Self> {")
