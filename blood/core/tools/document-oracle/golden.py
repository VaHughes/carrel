"""Writes core/src/document_golden_tests.blood from the Rust's answers:
golden.py WORK, after run.sh WORK."""
import importlib.util
import random
import struct
import subprocess
import sys
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
HERE = Path(__file__).resolve().parent
RUST = WORK / "target/release/dump"

CASES = {
    "paragraphs and breaks": [
        "", "\n\n", "one\ntwo\n\nthree\n", "a  \nb\\\nc<br>d\n", "a\r\nb\r\rc\r\n", "a\tb\tc\n\td\n", "\ufeffx\n",
        "caf\u00e9 \u4e2d\u6587 \U0001F468\u200D\U0001F469\u200D\U0001F467 e\u0301\n", "a\0b\n", "a\u200bb \u00adc\u2028d\ufff9e\n",
    ],
    "headings": [
        "# A\n\ntext\n\n## B\n\n### B\n\n# A\n", "Setext\n===\n\nTwo\n---\n", "# \n", "#\n\n###### six ######\n", "# `c` *e* [l](u) $x^2$\n",
        "# 1.2 Caf\u00e9 & Co. -- _x_\n\n[go](#12-caf\u00e9--co----x)\n", "> # quoted\n\n- # in an item\n", "# a\n## b\n#### c\n## d\n# e\n",
    ],
    "inline styles": [
        "*a* **b** ***c*** ~~d~~ `e` _f_ __g__\n", "**a *b* c** ~~*d*~~\n", "x^2^ H~2~O a^b c^ ~d\n", "`x^2^` ``a`b``\n",
        "\"quoted\" 'it' don't -- --- ... \\-- \\\"\n", "&amp; &lt; &copy; &#35;x &#0; &NotEqualTilde;\n", "\\*a\\* \\# \\[x\\]\n", "<kbd>Ctrl</kbd>+<b>C</b> x<sup>2</sup>\n",
    ],
    "links and addresses": [
        "[a](u) [b](u \"t\") [c][r] [r] [r][]\n\n[r]: /x 'y'\n", "<https://a.b/c> <me@x.org>\n", "see https://x.example/a--b. and www.example.com/x_(y), ok\n",
        "https://a.b/c?d=e&amp;f=\"g\" (http://q.r/s)\n", "**https://a.b/c** `https://a.b`\n", "[https://a.b](https://c.d)\n", "xhttps://a.b www. http:// www.a\n",
        "[a [b](c) d](e)\n", "[a](<b c>) [a](b(c)d) [a](javascript:x)\n",
    ],
    "wikilinks": [
        "[[Page]] [[Page|label]] [[a#b]] [[a b]]\n", "[[x|]] abc\n", "[[]] [[|]] [[a\n", "`[[x]]` ![[pic.png]]\n", "| [[a\\|b]] | c |\n|---|---|\n",
        "[[x|]]\n[[x|]]\n[word#\n", "*[[x|y]]* **[[z]]**\n",
    ],
    "tags": [
        "#tag and #a/b, not#this #1 #1a\n", "# head #tag\n\n\\#no `#no` #yes.\n", "#caf\u00e9 #\u4e2d\u6587 #e\u0301x\n", "(#a) [#b](u) #c-d_e #f#g\n", "#1e1e2e #fff #ffg #-x #x-\n",
        "https://a.b#c #d\n",
    ],
    "lists": [
        "- a\n- b\n  - c\n    1. d\n    2. e\n", "9. a\n10. b\n11. c\n", "- [ ] a\n- [x] b\n  - [X] c\n", "- a\n\n  b\n\n- c\n", "1) a\n1) b\n\n* c\n+ d\n",
        "- ```sh\n  ls\n  ```\n- > q\n- # h\n", "-\n- \n- x\n", "- a\n\n      code\n", "0. a\n", "999999999. a\n",
    ],
    "quotes and alerts": [
        "> a\n> b\n>\n> c\n", "> > a\n> b\n\nc\n", "> [!NOTE]\n> text\n", "> [!warning]\n> - a\n>   b\n", "> [!TIP]\n", "> - > a\n>   > b\n", "> [!IMPORTANT]\n> > [!CAUTION]\n> > x\n",
    ],
    "code": [
        "```rust\nfn main() {}\n```\n", "```\n\na\n\n```\n", "    a\n\tb\n", "```diff extra\n+a\n-b\n```\n", "~~~\n```\n~~~\n", "```x\nnever closed\n", "```\n```\n", "```c++ {.a}\nx\ty\n```\n",
    ],
    "tables": [
        "| a | b |\n|---|--:|\n| 1 | 22 |\n| 333 | 4 |\n", "|a|b|\n|:-:|-|\n|\u4e2d|x|y|\n|z|\n", "|a|\n|-|\n|`x\\|y`|\n|**b** [l](u)|\n", "> |a|b|\n> |-|-|\n> |c|d|\n",
        "|a|b|\n|-|-|\n||\n", "|a<br>b|\n|-|\n|$x^2$ x^2^|\n", "a|b\n-|-\n\u200bc|\u0301d\n",
    ],
    "footnotes": [
        "a[^1] b[^n]\n\n[^1]: one\n[^n]: two\n\n    more\n", "a[^x]\n", "[^1]: only\n", "a[^1]`[^1]`\n\n[^1]: b[^1]\n", "- a[^q]\n\n[^q]: - x\n    - y\n",
    ],
    "frontmatter": [
        "---\ntitle: x\ntags: [a, b]\n---\n\n# H\n", "+++\na = 1\n+++\nb\n", "---\na: b\nlonger_key: c\n  - d\n---\n", "---\nnot closed\n", "---\n---\nx\n", "---\nkey:\tv\nwww.a.b: c #t\n---\n", "\ufeff---\na: b\n---\n",
        "---\na: b\n...\nc\n", "x\n\n---\na: b\n---\n",
    ],
    "HTML and details": [
        "<div>\na *b*\n</div>\n", "<div>\n\na *b*\n\n</div>\n", "<details>\n<summary>S</summary>\n\nbody\n\n</details>\n\nafter\n", "<details><summary>A *b*</summary>c</details>\n",
        "<details>\n\n<details>\n<summary>in</summary>\n\nx\n\n</details>\n\n</details>\n", "<!-- a -->\nb <!-- c --> d\n", "<script>\nx\n</script>\ny\n", "<img alt=\"A b\" src=\"c\"> <img src=x>\n",
        "<a id=\"q\"></a>\n\nx <a name='r'>s</a>\n", "<p align=\"center\">\n  <b>x</b><br>\n  y\n</p>\n", "a < b > c <1>\n",
    ],
    "math": [
        "$x^2$ and $\\frac{a}{b}$\n", "$$\n\\sum_{i=1}^n i\n$$\n", "$5 and $6\n", "$$x$$ in $$y$$ text\n", "$\\bad{$ `$x$`\n", "- $$a+b$$\n", "$\\alpha$\u0301\n&Tab;x\n",
    ],
    "images, rules and definitions": [
        "![alt](u.png)\n", "a ![b *c*](d) e\n", "![](u)\n", "[![a](b)](c)\n", "***\n---\n- - -\n", "T\n: D\n: E\n\nU\n\n: F\n\n  G\n", "![a](b) ![c](d)\n", "> ---\n",
    ],
}


def ask(mode, cases):
    archive = WORK / "golden.arc"
    archive.write_bytes(b"".join(struct.pack("<II", len(c.encode()), 0) + c.encode() for c in cases))
    return subprocess.run([RUST, mode, archive], check=True, capture_output=True, text=True).stdout.split()


def parsed(cases):
    out = []
    for i in range(len(cases)):
        full = subprocess.run([RUST, "doc", WORK / "golden.arc", str(i)], check=True, capture_output=True, text=True).stdout
        out.append(full.split("\n@0 ")[0])
    return out


def literal(text):
    out = []
    for c in text:
        named = {"\n": "\\n", "\t": "\\t", "\r": "\\r", "$": "$$"}.get(c)
        out.append(named or ("\\" + c if c in '"\\' else c if " " <= c <= "~" else "\\u{%x}" % ord(c)))
    return '"' + "".join(out) + '"'


# Short random documents, so that no one's idea of what matters decides alone.
def archive(name):
    data, i, out = (WORK / f"{name}.arc").read_bytes(), 0, []
    while i < len(data):
        n = struct.unpack_from("<I", data, i)[0]
        out.append(data[i + 8 : i + 8 + n].decode())
        i += 8 + n
    return out


random.seed(29)
CASES["random documents"] = random.sample([p for p in archive("made_up") if 8 < len(p) < 90], 180)

out = """/// Written by blood/core/tools/document-oracle/golden.py from the Rust's answers.
/// Do not edit.
///
/// Each case is a source, the hash of all `describe_tests.blood` says of it
/// (every offset, there and back, included), the hashes of its rows and of what
/// a search finds in it, and the readable part of the first.
namespace carrel_core.describe

priv fn agree(src: str, all: str, laid_out: str, found: str, want: str) {
    let got = ""
    parsed(mut got, carrel_core.Document.parse(src), src)
    assert got == "$want\\n"
    let h = carrel_core.highlight.Highlighter.new()
    assert "$src: ${hex(hash(said("doc", src, mut h)))}" == "$src: $all"
    assert "$src: ${hex(hash(said("rows", src, mut h)))}" == "$src: $laid_out"
    assert "$src: ${hex(hash(said("find", src, mut h)))}" == "$src: $found"
}
"""
total = 0
for name, cases in CASES.items():
    everything, rows, find = (ask(m, cases) for m in ("doc", "rows", "find"))
    readable = parsed(cases)
    assert "panic" not in everything + rows + find
    for part in range(0, len(cases), 30):
        title = name if len(cases) <= 30 else f"{name}, {part + 1} on"
        out += f'\ntest "{title} match the Rust" {{\n'
        for case, a, b, c, want in list(zip(cases, everything, rows, find, readable))[part : part + 30]:
            out += f'    agree({literal(case)}, "{a}", "{b}", "{c}", r######"{want.rstrip(chr(10))}"######)\n'
        out += "}\n"
    total += len(cases)
(HERE.parents[1] / "src/document_golden_tests.blood").write_text(out)
print(total, "cases")
