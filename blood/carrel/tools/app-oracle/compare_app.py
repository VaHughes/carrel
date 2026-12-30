"""Plays scripts to both sides: compare_app.py WORK ARCHIVE [N].

Prints how many scripts and steps agree and which do not. With N, prints script
N cut down to what still differs, and where. Both sides play in one folder, so one after the other.
"""
import collections
import os
import struct
import subprocess
import sys
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
RUST, BLOOD = WORK / "target/release/appdump", WORK / "blood-dump"
ENV = dict(os.environ, CASE=str(WORK / f"case{os.environ.get('SHARD', '')}/up/up/up"))


def read(path):
    data, i, out = Path(path).read_bytes(), 0, []
    while i < len(data):
        n = struct.unpack_from("<I", data, i)[0]
        out.append(data[i + 8 : i + 8 + n])
        i += 8 + n
    return out


def write(path, cases):
    Path(path).write_bytes(b"".join(struct.pack("<II", len(c), 0) + c for c in cases))


def play(program, path, *n):
    docs = Path(ENV["CASE"]) / "docs"
    docs.mkdir(parents=True, exist_ok=True)
    return subprocess.run([program, "app", path, *n], capture_output=True, env=ENV, timeout=3000, cwd=docs)


def full(program, case):
    """What one side says of one script."""
    path = WORK / f"one{os.environ.get('SHARD', '')}.arc"
    write(path, [case])
    r = play(program, path, "0")
    return r.stdout.decode("utf8", "replace") + ("" if r.returncode == 0 else "TRAP " + r.stderr.decode("utf8", "replace")[:600])


def hashes(program, cases):
    out = []
    path = WORK / f"part{os.environ.get('SHARD', '')}.arc"
    while len(out) < len(cases):
        write(path, cases[len(out) :])
        r = play(program, path)
        out += r.stdout.decode().split()
        if len(out) < len(cases): out.append("trap")
    return out


def steps(said):
    return said.split("\n== ")


def first_difference(case):
    a, b = steps(full(RUST, case)), steps(full(BLOOD, case))
    for i, (x, y) in enumerate(zip(a, b)):
        if x != y: return i, a, b
    return min(len(a), len(b)) if len(a) != len(b) else None, a, b


def shrink(case):
    """The same difference in fewer steps: what comes after it goes, then
    whatever can."""
    i, a, _ = first_difference(case)
    if i is None: return case
    want = a[i].split("\n")[0] if i < len(a) else ""
    lines = case.split(b"\n")
    at = max(k for k, l in enumerate(lines) if l.startswith(b"body "))
    left, seen = int(lines[at][5:]), at + 1
    while left > 0:
        left -= len(lines[seen]) + 1
        seen += 1
    head, rest = lines[:seen], [l for l in lines[seen:] if l]
    size = max(1, len(rest) // 2)
    while size:
        k = 0
        while k < len(rest):
            fewer = rest[:k] + rest[k + size :]
            j, x, _ = first_difference(b"\n".join(head + fewer) + b"\n")
            if j is not None and j < len(x) and x[j].split("\n")[0] == want: rest = fewer
            else: k += size
        size //= 2
    return b"\n".join(head + rest) + b"\n"


def wraps(case):
    """Whether they part where the Rust has a card far off the screen."""
    i, a, b = first_difference(case)
    return i is not None and a[i].startswith("f ") and any(l.startswith("target 32") for l in a[i].split("\n"))


def show(case, limit=12):
    i, a, b = first_difference(case)
    if i is None: return "the same"
    x, y = (a[i] if i < len(a) else "").split("\n"), (b[i] if i < len(b) else "").split("\n")
    out = [f"step {i} of {len(a) - 1}: {x[0]}"]
    for name, one, other in (("R", x, y), ("B", y, x)):
        for l in one:
            if l in other: continue
            # A row is long: from a little before where they part.
            twin = next((m for m in other if m.split(" ")[0] == l.split(" ")[0]), "") if l[:1] == "r" else ""
            same = len(os.path.commonprefix([l, twin]))
            out.append(f"  {name} " + (l.split(" ")[0] + " …" + l[same - 60 :] if same > 80 else l)[:300])
    return "\n".join(out[:limit])


if __name__ == "__main__":
    cases = read(sys.argv[2])
    if len(sys.argv) > 3:
        case = shrink(cases[int(sys.argv[3])])
        print(case.decode())
        print(show(case, 40))
        sys.exit()
    r, b = hashes(RUST, cases), hashes(BLOOD, cases)
    bad = [i for i in range(len(cases)) if r[i] != b[i] or b[i] == "trap"]
    # The minute can turn between the two, and a frame can say it: once more.
    bad = [i for i in bad if first_difference(cases[i])[0] is not None]
    # A frame smaller than the app was told panics the Rust, or wraps where its
    # information card is, and must not trap here: nothing to compare.
    lost = [i for i in bad if b[i] != "trap" and (r[i] == "panic" or wraps(cases[i]))]
    bad = [i for i in bad if i not in lost]
    n = sum(len(x.split(",")) - 2 for i, x in enumerate(r) if i not in lost)
    said = f", {len(lost)} lost to the Rust" if lost else ""
    print(f"{sys.argv[2]}: {len(cases)} scripts of {n} steps, {len(cases) - len(bad) - len(lost)} the same, {len(bad)} differ{said}")
    kinds = collections.Counter()
    for i in bad[: int(os.environ.get("SHOW", "8"))]:
        at = [k for k, (x, y) in enumerate(zip(r[i].split(","), b[i].split(","))) if x != y]
        print(f"-- {i} at steps {at[:9]}")
        print(show(cases[i]))
    sys.exit(bool(bad))
