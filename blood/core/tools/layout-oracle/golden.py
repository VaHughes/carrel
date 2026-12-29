"""Writes the committed golden tests from the Rust's answers: golden.py WORK,
after run.sh WORK. Rewrites core/src/{unicode,layout}_golden_tests.blood and
the word tables in core/src/layout_words_tests.blood."""
import random
import subprocess
import sys
from pathlib import Path

WORK = Path(sys.argv[1])
SRC = Path(__file__).resolve().parents[2] / "src"
RUST = WORK / "target/release/dump"
HEAD = "/// Written by blood/core/tools/layout-oracle/golden.py from the Rust's answers.\n/// Do not edit.\n"
random.seed(14)


def ask(mode, texts, *rest):
    (WORK / "golden.hex").write_text("".join(t.encode().hex() + "\n" for t in texts))
    subprocess.run([RUST, mode, WORK / "golden.hex", *rest, WORK / "golden.out"], check=True)
    return (WORK / "golden.out").read_text().split("\n")[:-1]


def corpus(name):
    return [bytes.fromhex(l).decode() for l in (WORK / f"{name}.hex").read_text().split("\n")[:-1]]


def literal(text):
    out = []
    for c in text:
        if c in '"\\$':
            out.append("\\" + c)
        elif " " <= c <= "~" or c in "日本語한국中文字符，。":
            out.append(c)
        else:
            out.append("\\u{%x}" % ord(c))
    return '"' + "".join(out) + '"'


def points(text):
    return " ".join("%04X" % ord(c) for c in text)


# --- breaks, clusters and widths ---------------------------------------------
sets = {
    "CRATES": ("the crates' own strings, the official grapheme tests among them", corpus("crates")),
    "PAIRS": ("pairs across every line-break, cluster and width class", random.sample(corpus("classes3"), 700)),
    "MIXED": ("random joins, flags, marks and scripts", random.sample([t for t in corpus("mix") if len(t) < 9], 500)),
}
out = HEAD + '''///
/// A case a line: code points, then the line breaks (`!` when mandatory), then
/// each cluster as `end:width`, then the width of the whole.
namespace carrel_core.layout

priv fn answers(points: str) -> str fails { std.Malformed, std.Overflow } {
    let text = ""
    for p in points.split(" ") {
        if p.len() > 0 { std.text.push_scalar(mut text, std.num.parse_u64_radix(p, 16)?.to_u32()) }
    }
    let out = ""
    carrel_core.linebreak.each_break(text, { at, must => out.push(if must { "${at}! " } else { "${at} " }) })
    out.push("|")
    let at: u64 = 0
    while at < text.len() {
        let end = carrel_core.grapheme.next(text, at)
        out.push("$end:${carrel_core.width.str_width(text[at..end])} ")
        at = end
    }
    out.push("|${carrel_core.width.str_width(text)}")
    out
}

priv fn agree(cases: str) fails { std.Malformed, std.Overflow } {
    for line in cases.lines() {
        let at = line.find("|") ?? 0
        let points = line[..at].clone()
        let got = answers(points)?
        assert "$points|$got" == line
    }
}
'''
for name, (what, texts) in sets.items():
    texts = list(dict.fromkeys(t for t in texts if t))
    lines = []
    for t, line in zip(texts, ask("texts", texts)):
        breaks, _, clusters, width = line.split("|")
        breaks = breaks.replace("!", "! ")
        clusters = " ".join(":".join(c.split(":")[:2]) for c in clusters.split()) + " "
        lines.append(f"{points(t)}|{breaks}|{clusters}|{width.split()[0]}")
    out += f'\npriv const {name}: str = r##"' + "\n".join(lines) + '"##\n'
    out += f'test "{what} match the Rust" {{ agree({name})? }}\n'
(SRC / "unicode_golden_tests.blood").write_text(out)

# --- rows --------------------------------------------------------------------
HASH = "3f2a9c4e8b7d6a5f4e3d2c1b0a9f8e7d6c5b4a39"
PROSE = "the reader keeps documentation readable when the terminal becomes uncomfortably narrow for ordinary paragraphs"
FAMILY = "\U0001F468\u200D\U0001F469\u200D\U0001F467"
texts = {
    "prose": PROSE,
    "a hash in prose": f"commit {HASH} landed",
    "Chinese and Japanese": "日本語の文章は、どこでも折り返せる。「引用」と（括弧）もある。中文字符，也一样。",
    "Korean": "한국어 문장은 띄어쓰기에서 줄이 바뀝니다. 한국어 문장.",
    "emoji": f"ok {FAMILY}{FAMILY} \U0001F1EF\U0001F1F5\U0001F1EB\U0001F1F7\U0001F1E9 \u2764\uFE0F\u2764 1\uFE0F\u20E3 \U0001F44B\U0001F3FD done",
    "combining marks": "cafe\u0301 re\u0301sume\u0301 n\u0303\u0323o a\u0301\u0302\u0303\u0304bc e\u0301e\u0301e\u0301e\u0301e\u0301e\u0301",
    "Arabic and Hebrew": "السلام عليكم ورحمة الله لا إله שלום עולם",
    "Thai and Hindi": "ภาษาไทยไม่มีช่องว่างระหว่างคำ हिन्दी में क्षमा कीजिए",
    "soft hyphens": "x Donau\u00ADdampf\u00ADschiff\u00ADfahrts\u00ADgesellschaft super\u00ADcali\u00ADfragilistic \u00AD y\u00AD",
    "line ends": "one\r\ntwo two\rthree\u2028four\u0085five\u000Bsix\n\n\nseven ",
    "an unbroken run": "x" * 90 + " y",
    "code": "    let result = compute(alpha, beta, \"0123456789abcdef0123\");\n\n        return documentation;\n",
    "paths and options": "use the -v flag, --help or src/main/very/long/path at https://example.com/a/b?c=d&e=f (e-mail)",
    "dashes and spaces": "\u2014  \u2014 x \u2014   \u2014\u2014 y ( documentation ) \u00AB a \u00BB",
    "frontmatter": "title: one two three four five six seven\nid: x\ntags:    documentation, international\n  - nested thing that wraps\nlongkeyname: https://example.com/a/very/long/address\n",
    "compounds": "Die Donaudampfschifffahrtsgesellschaft und die Überraschungsmannschaft fahren international.",
    "options after a zero-width space": "a\u200B-v b\u200B\u2010x c",
    "a word behind more punctuation than is looked past": "x " + "(" * 280 + "documentation b",
    "prose at the full measure": f"{PROSE} international documentation {PROSE} documentation uncomfortably {PROSE}",
    "nothing": "",
    "spaces": "          ",
}
WIDTHS = [1, 2, 3, 5, 8, 12, 16, 22, 30, 40, 68, 69, 70, 71, 72, 80, 120]
answers = {}
for line in ask("golden", list(texts.values()), ",".join(map(str, WIDTHS))):
    i, config, width, rows = line.split(" ", 3)
    answers.setdefault((int(i), int(config)), {}).setdefault(rows, []).append(width)
out = HEAD + '''///
/// A line is `config widths|rows`; see `wrapped` for the configs. A row is
/// `start-end@indent`, then `f` for the block's first, `c` for a continuation,
/// `h` for a hyphen and `m` for a mark; the count follows.
namespace carrel_core.layout

priv fn wrapped(text: str, config: u64, width: u16) -> str {
    let c = config
    let german = c == 9
    let soft = c == 2 || c == 3 || c == 5 || c == 6 || c == 10
    let at = Slice {
        doc_base: if c == 3 { 1000 } else { 0 },
        block: carrel_core.BlockIdx { raw: 0 },
        width: width,
        indent: if c == 3 { 3 } else if c == 7 { 5 } else if c == 8 { 2 } else { 0 },
        code: c == 1 || c == 7 || c == 10,
        meta: if c == 8 { .Some(MetaCol { value_col: 9, format: .Yaml }) } else { .None },
        division: if c == 4 || c == 5 || c == 10 { .Overwide } else if c == 6 || c == 7 { .Never } else { .Fill },
    }
    let out = ""
    let first = true
    let n = wrap_slice(text, at, { g => cluster_width(g) }, mut first, { r =>
        out.push("${r.doc.start}-${r.doc.end}@${r.indent}")
        if r.first_in_block { out.push("f") }
        if r.continued { out.push("c") }
        if r.hyphen { out.push("h") }
        if r.split { out.push("m") }
        out.push(" ")
    }, { s => if german { german_word(s) } else if soft { english_word(s) } else { .None } }, { s =>
        if german { german_points(s) } else { english_points(s) }
    }, { r =>
        // Config 3: the first 16 bytes of every 48 are a run that must not divide.
        let hit = false
        for b in r.start..r.end {
            if c == 3 && (b - 1000) % 48 < 16 { hit = true }
        }
        hit
    })
    "$out=$n"
}

priv fn agree_rows(text: str, cases: str) fails { std.Malformed, std.Overflow } {
    for line in cases.lines() {
        let bar = line.find("|") ?? 0
        let space = line.find(" ") ?? 0
        let config = std.num.parse_u64(line[..space])?
        let widths = line[space + 1..bar].clone()
        for width in widths.split(",") {
            let got = wrapped(text, config, std.num.parse_u64(width)?.to_u16())
            assert "$config $width|$got" == "$config $width|${line[bar + 1..]}"
        }
    }
}
'''
count = 0
for i, (name, text) in enumerate(texts.items()):
    lines = []
    for config in range(11):
        for rows, widths in answers[i, config].items():
            lines.append(f"{config} {','.join(widths)}|{rows}")
            count += len(widths)
    out += f'\ntest "rows of {name} match the Rust" {{\n    agree_rows({literal(text)}, r##"' + "\n".join(lines) + '"##)?\n}\n'
(SRC / "layout_golden_tests.blood").write_text(out)

# --- the words the tests divide -----------------------------------------------
shy = "\u00AD"
asked = list(texts.values()) + [
    "documentation", "international", "(readable),", "antidisestablishmentarianism", "quick", "brown", "the",
    "documentation international (readable), antidisestablishmentarianism ",
    "aaaa bbbb cccc documentation dddd eeee ffff gggg",
    "aaaa bbbb cccc Documentation dddd eeee ffff",
    "aaaa bbbb cccc docs/documentation dddd eeee",
    "aaaa bbbb cccc documentation_index dddd eeee",
    "aaaa bbbb cccc self-documentation dddd eeee",
    "aaaa bbbb cccc documentation-first dddd eee",
    "aaaa bbbb cccc xx\u2014documentation dddd eeee",
    "aaaa bbbb cccc documentation\u2014xx dddd eeee",
    "Run configurationdocumentation and international documentation follows.",
    "the documentation reader becomes uncomfortably international",
    "A para\u00ADgraph of some docu\u00ADmentation with 0123456789abcdef0123 in it.",
    f"Auf der Donau{shy}dampf{shy}schiff{shy}fahrts{shy}gesellschaft fährt man.",
    "Die Donaudampfschifffahrtsgesellschaft fährt.",
]
ask("rows", asked, WORK / "golden.words")
found = {(1): [], (2): []}
cuts = {}
for line in (WORK / "golden.words").read_text().split("\n")[:-1]:
    kind, language, word, *rest = line.split(" ")
    word = bytes.fromhex(word).decode()
    if kind == "w" and rest[0] != "-":
        found[int(language)].append((word, int(rest[0]), int(rest[1])))
    elif kind == "d":
        cuts[int(language), word] = rest[0]
out = HEAD + '''///
/// Hyphenation is another package. These stand in for it: the true answer for
/// every word the tests divide, and "no word here" for the rest. A line is the
/// content asked about, its word as `start-end`, and `letters:byte` points.
namespace carrel_core.layout

priv fn entry(table: str, content: str) -> Option<Vec<str>> {
    for line in table.lines() {
        let f = line.split("\\t")
        if f[0] == content { return .Some(f) }
    }
    .None
}
priv fn number(s: str) -> u32 {
    let n = std.num.parse_u32(s) ?? 0xFFFF_FFFF
    assert n != 0xFFFF_FFFF
    n
}
priv fn word_from(table: str, content: str) -> Option<carrel_core.Span> {
    let .Some(f) = entry(table, content) else { return .None }
    let at = f[1].split("-")
    .Some(carrel_core.Span { start: number(at[0]), end: number(at[1]) })
}
/// The points of `word`, from the first line whose word it is.
priv fn points_from(table: str, word: str) -> Vec<WordPoint> {
    let out: Vec<WordPoint> = []
    for line in table.lines() {
        let f = line.split("\\t")
        let at = f[1].split("-")
        if f[0][number(at[0]).to_u64()..number(at[1]).to_u64()] == word {
            for p in f[2].split(",") {
                let q = p.split(":")
                if q.len() == 2 { out.push(WordPoint { letters: number(q[0]), byte: number(q[1]) }) }
            }
            break
        }
    }
    out
}
priv fn english_word(content: str) -> Option<carrel_core.Span> { word_from(ENGLISH, content) }
priv fn english_points(word: str) -> Vec<WordPoint> { points_from(ENGLISH, word) }
priv fn german_word(content: str) -> Option<carrel_core.Span> { word_from(GERMAN, content) }
priv fn german_points(word: str) -> Vec<WordPoint> { points_from(GERMAN, word) }
'''
for name, language in (("ENGLISH", 1), ("GERMAN", 2)):
    rows = []
    for content, start, end in found[language]:
        word = content.encode()[start:end].decode()
        rows.append(f"{content}\t{start}-{end}\t{cuts.get((language, word), '')}")
    out += f'\npriv const {name}: str = r##"' + "\n".join(rows) + '"##\n'
(SRC / "layout_words_tests.blood").write_text(out)
print(count, "row cases,", sum(len(f) for f in found.values()), "words")
