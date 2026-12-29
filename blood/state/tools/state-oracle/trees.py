"""Writes what the Markdown corpus does not cover: trees.py WORK SEED PLACES FILES.

`WORK/places.arc`: PLACES pairs, a document and an edit of it, one after the
other. `WORK/front.arc`: twice as many pieces of frontmatter. `WORK/tree`: FILES documents in nested folders that link to each other,
carry tags and frontmatter, and are damaged now and then, with `WORK/tree.list`
naming them. Uses the archives that document-oracle/corpus.py leaves in WORK.
"""
import os
import random
import shutil
import struct
import sys
from pathlib import Path

WORK, SEED, PLACES, FILES = Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
rng = random.Random(SEED)


def read(name):
    data, i, out = (WORK / f"{name}.arc").read_bytes(), 0, []
    while i < len(data):
        n = struct.unpack_from("<I", data, i)[0]
        out.append(data[i + 8 : i + 8 + n].decode())
        i += 8 + n
    return out


SMALL = [c for c in read("suite") + read("docs") if len(c) < 20000]
PARTS = ["Same.", "Repeated caf\u00e9.", "# Title", "## Fixed", "See the manual.", "- item\n- item", "\"Quoted\" -- text... https://a.b/c",
         "```rust\nfn main() {}\n```", "| a | b |\n|---|---|\n| c | d |", "> quote\n> more", "x $a^2$ y &amp; z", "1. one\n2. two", "---", "Other text here."]


def document():
    if rng.random() < 0.5:
        return "\n\n".join(rng.choice(PARTS) for _ in range(rng.randint(1, 14))) + "\n"
    return rng.choice(SMALL)


def edited(text):
    blocks = text.split("\n\n")
    for _ in range(rng.randint(0, 4)):
        i = rng.randrange(len(blocks) + 1)
        what = rng.randrange(6)
        if what == 0:
            blocks.insert(i, rng.choice(PARTS))
        elif what == 1 and blocks:
            blocks.insert(i, rng.choice(blocks))
        elif i < len(blocks):
            if what == 2:
                del blocks[i]
            elif what == 3:
                blocks[i] += " reworded"
            elif what == 4:
                j = rng.randrange(len(blocks))
                blocks[i], blocks[j] = blocks[j], blocks[i]
            else:
                at = rng.randrange(len(blocks[i]) + 1)
                blocks[i] = blocks[i][:at] + rng.choice(["", "x", "\u00e9", "*", "\n"]) + blocks[i][at + rng.randrange(3) :]
    return "\n\n".join(blocks)


with open(WORK / "places.arc", "wb") as f:
    for _ in range(PLACES):
        before = document()
        for case in (before, edited(before)):
            b = case.encode("utf8", "replace")
            f.write(struct.pack("<II", len(b), 0) + b)

# Frontmatter, mostly broken.
BITS = ["tags", "tag", "Tags", "'tags'", '"tag"', "title", ":", ": ", "=", " = ", "[", "]", ",", ", ", "- ", "-", "\n", "\n", "\n  ", "\r\n", "#", " #", " # ",
        '"', "'", " ", "\t", "\u00a0", "rust", "Rust", "rustlang", "web dev", "web  dev", "dev", "valentine's", "c#", "null", "~", "a/b", "/", "\u00e9", "\u0130x",
        "\u03a3", "_", "x" * 70, "\u0007", "---\n", "+++\n"]
with open(WORK / "front.arc", "wb") as f:
    for _ in range(PLACES * 2):
        case = rng.choice(["", "---\n", "---\n", "+++\n"]) + "".join(rng.choice(["tags: ", "tags = ", ""]) if rng.random() < 0.1 else rng.choice(BITS) for _ in range(rng.randint(1, 24)))
        case += rng.choice(["", "\n---\n", "\n+++\n#z"])
        b = case.encode()
        f.write(struct.pack("<II", len(b), 0) + b)

TREE = WORK / "tree"
shutil.rmtree(TREE, ignore_errors=True)
FOLDERS = ["", "notes", "notes/deep", "Other Place", "notes/caf\u00e9", ".hidden"]
STEMS = ["guide", "Guide", "arch", "read me", "a#b", "caf\u00e9", "x%20y", "q?z", "long-name", "README", "n", "(par)"]
TAGS = ["rust", "Rust", "web dev", "project/alpha", "Project/Beta", "project//alpha", "c#", "\u00e9moji", "null", "a/b/c/d/e/f/g", "x", "zebra", "//", "v1.2", "\u0141\u00f3d\u017a"]
names = []
for i in range(FILES):
    stem = rng.choice(STEMS) + ("" if i % 3 else str(i))
    name = "/".join(p for p in (rng.choice(FOLDERS), stem + rng.choice([".md", ".md", ".markdown"])) if p)
    if name not in names: names.append(name)


def link(here):
    there = rng.choice(names)
    dest = os.path.relpath(there, os.path.dirname(here) or ".") if rng.random() < 0.8 else there
    if rng.random() < 0.5:
        for c in "%# ?":
            dest = dest.replace(c, "%%%02X" % ord(c))
    dest += rng.choice(["", "", "#part", "?x"])
    return rng.choice([f"[l](<{dest}>)", f"[l]({dest})", f"[[{Path(there).stem}]]", f"[[{dest.removesuffix('.md')}|w]]", f"see {Path(there).stem}", f"![i](<{dest}>)"])


def front():
    some = [rng.choice(TAGS) for _ in range(rng.randint(0, 5))]
    fence, sep = rng.choice([("---", ": "), ("---", ": "), ("+++", " = ")])
    quoted = [rng.choice([t, f'"{t}"', f"'{t}'", f'"#{t}"']) for t in some]
    tags = rng.choice([
        f"tags{sep}[{', '.join(quoted)}]", "tags" + sep.rstrip() + "".join(f"\n  - {t}" for t in quoted), f"tag{sep}{', '.join(some)}",
        f"Tags{sep}{' '.join(some)} # note", f"'tags'{sep}[{', '.join(quoted)}", f"\"tags\"{sep}[{',\n '.join(quoted)}]",
    ])
    title = rng.choice([f"title{sep}\"The *Title* {rng.randrange(99)}\"", f"title{sep}", f"'title'{sep}Plain", "x: y", f"note{sep}" + "y" * rng.choice([10, 3000, 70000])])
    lines = [tags, title]
    rng.shuffle(lines)
    return f"{fence}\n" + "\n".join(lines) + f"\n{rng.choice([fence, fence, fence, '...', ''])}\n"


for name in names:
    body = [front()] if rng.random() < 0.5 else []
    for _ in range(rng.randint(0, 8)):
        body.append(rng.choice([link(name), f"a #{rng.choice(TAGS)} b", f"**#{rng.choice(TAGS)}** `#code`", document(), "needle " + rng.choice(["here", "and needle", "NEEDLE", "nee*dle*"]), "$x^2$ and x\u00b2 -- caf\u00e9"]))
    data = "\n\n".join(body).encode("utf8", "replace")
    if rng.random() < 0.1 and data:
        for _ in range(rng.randint(1, 6)):
            at = rng.randrange(len(data))
            data = data[:at] + bytes([rng.choice([0xE9, 0xFF, 0x80, 0xE2, 0xF0, 0x0D, 0x00])]) + data[at + 1 :]
    path = TREE / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    when = 1_700_000_000 + rng.randrange(40)
    os.utime(path, (when, when))
listed = [str((TREE / n).resolve()) for n in names] + [str(TREE.resolve() / "gone.md"), str(TREE.resolve())]
(WORK / "tree.list").write_text("\n".join(listed) + "\n")
