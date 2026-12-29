"""Compares two outputs line by line: cmp.py RUST BLOOD [CASES]."""
import sys

a, b = (open(p, newline="").read().split("\n") for p in sys.argv[1:3])
if len(a) != len(b):
    # Lines only one side has would shift all the rest: compare as sets.
    print(sys.argv[2], "lines", len(a) - 1, len(b) - 1, "only rust", len(set(a) - set(b)), "only blood", len(set(b) - set(a)))
    print("  ", " ".join(sorted(set(a) ^ set(b)))[:1500])
    sys.exit()
c = open(sys.argv[3], newline="").read().split("\n") if len(sys.argv) > 3 else a
at = lambda x, i: x[i] if i < len(x) else ""
bad = [i for i in range(max(len(a), len(b))) if at(a, i) != at(b, i)]
print(sys.argv[2], "lines", len(a) - 1, len(b) - 1, "differ", len(bad))
for i in bad[:8]:
    print(at(c, i)[:150], "\n  rust ", at(a, i)[:300], "\n  blood", at(b, i)[:300])
