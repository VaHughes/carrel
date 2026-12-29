"""Counts the cases on which rust.* and blood.* differ, in this folder."""
import sys

bad = 0
for name in "scalars pairs3 classes3 mix crates emoji docs cols chunks rows".split():
    rust, blood = (open(f"{side}.{name}").read().split("\n")[:-1] for side in ("rust", "blood"))
    if name == "rows":  # a hash for each width, on a line for each text and config
        rust, blood = ([case for line in side for case in line.split()] for side in (rust, blood))
    differ = [i for i, (a, b) in enumerate(zip(rust, blood)) if a != b]
    bad += len(differ) + abs(len(rust) - len(blood))
    print(f"{name}: {len(rust)} Rust, {len(blood)} Blood, {len(differ)} differ {differ[:5] or ''}")
sys.exit(bad != 0)
