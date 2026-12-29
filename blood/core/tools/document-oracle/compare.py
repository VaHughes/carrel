"""Compares two files of hashes: compare.py NAME RUST BLOOD. A case the Rust
panicked on is counted apart."""
import sys
from pathlib import Path

name, rust, blood = sys.argv[1], *(Path(p).read_text().split() for p in sys.argv[2:4])
panics = rust.count("panic")
bad = [i for i, a in enumerate(rust) if a != "panic" and blood[i:i + 1] != [a]]
print(f"{name}: {len(rust)} cases, {len(rust) - panics - len(bad)} match, {len(bad)} differ {bad[:12]}, {panics} the Rust panics on")
sys.exit(1 if bad or len(rust) != len(blood) or not rust else 0)
