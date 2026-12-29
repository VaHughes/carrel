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
