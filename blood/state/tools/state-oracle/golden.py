"""Writes the golden tests from the Rust's answers: golden.py WORK, after
build.sh WORK. Every input is made up here."""
import struct
import subprocess
import sys
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
BLOOD = Path(__file__).resolve().parents[3]
RUST = WORK / "target/release/dump"
NOTE = "/// Written by blood/state/tools/state-oracle/golden.py from the Rust's answers.\n/// Do not edit.\n"


def literal(text):
    out = []
    for c in text:
        named = {"\n": "\\n", "\t": "\\t", "\r": "\\r", "$": "$$"}.get(c)
        out.append(named or ("\\" + c if c in '"\\' else c if " " <= c <= "~" else "\\u{%x}" % ord(c)))
    return '"' + "".join(out) + '"'


def ask(mode, case):
    archive = WORK / "golden.arc"
    archive.write_bytes(struct.pack("<II", len(case.encode()), 0) + case.encode())
    return subprocess.run([RUST, mode, archive, "0"], check=True, capture_output=True).stdout.decode()


HTML = {
    "text cannot become markup": [
        "a < b && c > \"d\" 'e' &lt;script&gt;\n", "`<img src=x onerror=alert(1)>`\n", "```\n</pre><script>alert(1)</script>\n```\n",
        "<script>alert(1)</script>\n\n<b onclick=x>shown</b>\n", "$<b>$ and $$</pre><i>$$\n", "| <x | \\| &lt;td> |\n|---|---|\n| </table> | `<` |\n",
        "&#0;a\0b &#13;c\n", "&amp;amp; &amp;lt;\n",
    ],
    "attributes cannot be left": [
        "```a\"onload=x&<b>\nx\n```\n", "# a\" onclick=\"x\n", "# <b>&amp;\"\n", "[^\"x<]\n\n[^\"x<]: note\n",
        "![a](x\"onerror=\"y) ![b](<a&b <c>)\n\n![c](javascript:x)\n", "12345\\. x\n\n7) y\n",
    ],
    "links name only themselves": [
        "[a](javascript:alert(1)) [b](https://x.example/\"><b>) <me@x.org>\n", "[[page\"|<b>]] and [[#x]]\n", "[**a** `b` *c*](u) https://x.example/a?b&c\n",
        "[go](#carrel-link-9)\n\n# carrel-link-0\n", "[a [b](c) d](e) [](empty)\n",
    ],
    "blocks": [
        "# A\n\n## A\n\n### B *i*\n\npara\nsoft  \nhard\n", "- a\n  1. b\n- [ ] c\n- [x] d\n\n> q\n> > r\n> - s\n", "> [!NOTE]\n> n\n\n> [!CAUTION]\n> - c\n",
        "---\ntitle: <t>\ntags: [a, b]\n---\n\nx\n", "| a | b |\n|:-:|--:|\n| 1 | **2** |\n| | [c](d) |\n", "T\n: D\n\n***\n\n![cap *x*](u.png)\n",
        "a[^1]\n\n[^1]: one\n", "- - - a\n\n1. - > b\n", "> > > > deep\n", "<details>\n<summary>S</summary>\n\nb\n\n</details>\n", "",
    ],
    "code and formulas": [
        "```rust\nfn main() { /* \"<\" */ let x = 1 < 2; }\n```\n", "```diff\n-a <b\n+a &b\n```\n", "```\n\nfirst line blank\n```\n", "$$\n\\frac{a}{b}\n$$\n\nx $y^2$ z\n",
        "    a\r\n    b\n",
    ],
    "styles": ["***a** b* ~~c `d`~~ x^2^ H~2~O\n", "**a***b*`c` **`d`**\n", "caf\u00e9 **\u4e2d\u6587** \U0001F468\u200D\U0001F469 *\u0301x*\n"],
}


def html():
    out = [NOTE, "///\n/// An image is vouched for when its address has an odd length.\nnamespace carrel_core.html\n\n",
           "priv fn agree(src: str, want: str) {\n    let h = carrel_core.highlight.Highlighter.new()\n"
           "    let p = page_with(carrel_core.Document.parse(src), mut h, { u => if u.len() % 2 == 1 { Option.Some(\"file:///$u\") } else { .None } })\n"
           "    let got = p.html\n    for s in p.segments { got.push(\"\\n${s.start}-${s.end}\") }\n    assert got == want\n}\n"]
    for name, cases in HTML.items():
        out.append(f'\ntest "the page matches the Rust: {name}" {{\n')
        for c in cases:
            out.append(f"    agree({literal(c)}, {literal(ask('html', c))})\n")
        out.append("}\n")
    (BLOOD / "core/src/html_golden_tests.blood").write_text("".join(out))


PLACES = [
    "# Doc\n\nIntro.\n\nSame.\n\nSame.\n\nEnd.\n",
    "\"Quoted\" caf\u00e9 -- it's\n\n- a\n- [x] $x^2$ b\n\nSame.\n\n> Same.\n",
    "| a | b |\n|---|---|\n| c | &amp; |\n\n```rust\nfn main() {}\n```\n\n<https://a.b/c>\n",
    "---\ntitle: x\ntags: [a]\n---\n\n\u4e2d\u6587 \U0001F468\u200D\U0001F469 x\n",
]


def places():
    out = [NOTE, "///\n/// These are what lands in the user's files, which both builds read.\nnamespace carrel_state.place\n\n",
           "priv fn agree(src: str, want: str) {\n    let doc = carrel_core.Document.parse(src)\n    let got = \"\"\n    let n: u64 = 0\n    let at: u64 = 0\n"
           "    // Every third character.\n"
           "    while at < doc.text.len() {\n        if n % 3 == 0 { got.push(\"${Place.kept(doc, byte(at.to_u32())).encode()}\\n\") }\n"
           "        at += std.text.decode_char(doc.text, at).len\n        n += 1\n    }\n    assert got == want\n}\n\n",
           'test "places are kept as the Rust keeps them" {\n']
    out += [f"    agree({literal(c)}, {literal(ask('kept', c))})\n" for c in PLACES] + ["}\n"]
    (BLOOD / "state/src/place_golden_tests.blood").write_text("".join(out))


FRONTS = [
    "---\ntags: [rust, \"web  dev\", 'a, b', dev] # why\ntitle: rust\n---\n\nOn #Rust and #notes/daily, **#bold**\n",
    "tags:\n  - rustlang\n\n  - rust # x\n  - \"#in box\"\n-\n- null\nx: y\n- stray\n",
    "'tags' = [\"a\",\n  'b/c', # d\n  \"\u00c9t\u00e9\"]\r\nTAG = c# \u0130 \u03a3\u03a3\n",
    "tag: valentine's day, rock'n'roll\ntags: a//B /\u00a0c\n",
    "+++\ntags=[a,A , ~, ]\n+++\n`#no` C#x page#y \\#z #42 #4x\n",
]


def tags():
    out = [NOTE, "namespace carrel_state.tags\n\n", """/// The tags in `src`, then what all of it holds read as YAML and as TOML, and
/// where, each with its key.
priv fn agree(src: str, want: str) {
    let got = "${if may_hold_inline_tag(src) { "true" } else { "false" }} ${std.text.join(tags_in(src), ";")}\\n"
    for format in [carrel_core.MetaFormat.Yaml, .Toml] {
        got.push("${std.text.join(parse_tags(src, format), ";")}\\n")
        for p in spans(src, format) { got.push("${p.at.start} ${p.at.end} ${p.tag} ${key(p.tag)}\\n") }
    }
    assert got == want
}

test "tags are read where the Rust reads them" {
"""]
    out += [f"    agree({literal(c)}, {literal(ask('tags', c))})\n" for c in FRONTS] + ["}\n"]
    (BLOOD / "state/src/tags_golden_tests.blood").write_text("".join(out))


html()
places()
tags()
