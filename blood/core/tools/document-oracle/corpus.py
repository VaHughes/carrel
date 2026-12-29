"""Writes the inputs: corpus.py WORK REPO files | corpus.py WORK REPO fuzz SEED COUNT.

`files` gives the parser's own test suites, every Markdown file of the repo and
the cargo registry, and this repo's history as diffs, whole and damaged. `fuzz`
gives random and damaged documents. An archive is, for each case, its length,
four bytes of nothing, and its text.
"""
import random
import re
import struct
import subprocess
import sys
from pathlib import Path

WORK, REPO = Path(sys.argv[1]), Path(sys.argv[2])
REGISTRY = Path.home() / ".cargo/registry/src"
SKIP = {"node_modules", "target", ".git"}


def write(name, cases):
    with open(WORK / f"{name}.arc", "wb") as f:
        for case in cases:
            b = case.encode("utf8", "replace")
            f.write(struct.pack("<II", len(b), 0) + b)


def read(name):
    data, i, out = (WORK / f"{name}.arc").read_bytes(), 0, []
    while i < len(data):
        n = struct.unpack_from("<I", data, i)[0]
        out.append(data[i + 8 : i + 8 + n].decode())
        i += 8 + n
    return out


def suite():
    home = next(REGISTRY.glob("*/pulldown-cmark-0.13.6"))
    out = []
    for p in sorted(home.glob("tests/suite/*.rs")):
        out += [m[2] for m in re.finditer(r'let original = r(#+)"(.*?)"\1;', p.read_text(), re.S)]
    return out + [p.read_text() for p in sorted(home.rglob("*.txt")) + sorted(home.rglob("*.md"))]


def docs():
    paths = [p for p in REPO.rglob("*.md") if not SKIP & set(p.parts)]
    paths += list((REPO / "crates/carrel/tests/corpus").glob("*")) + list(REGISTRY.rglob("*.md"))
    texts = [p.read_bytes().decode("utf8", "replace") for p in paths if p.is_file() and p.stat().st_size < 3_000_000]
    return list(dict.fromkeys(texts))


def git(*args):
    return subprocess.run(["git", "-C", REPO, *args], capture_output=True, check=True).stdout.decode("utf8", "replace")


def diffs():
    out = []
    for i, sha in enumerate(git("rev-list", "HEAD").split()):
        out.append(git("show", sha))
        if i % 4 == 0: out.append(git("format-patch", "--stdout", "-1", sha))
        if i % 4 == 1: out.append(git("show", "--stat", "-p", "--format=fuller", sha))
        if i % 4 == 2: out.append(git("show", "--cc", "--name-status", sha))
        if i % 7 == 0: out += [git("log", "--stat", "-20", sha), git("log", "--numstat", "-20", sha)]
        if i % 30 == 0: out += [git("log", "-p", "-8", sha), git("log", "--raw", "-20", sha)]
    return [o for o in out if o]


def damaged(whole):
    marks = ["`", "<", "$", "[", "&amp;", "\\", "--", "#", "    ", "\t", "\r", "|", "\u00e9", "- ", ""]
    out = []
    for _ in range(20000):
        lines = r.choice(whole).split("\n")
        a = r.randrange(len(lines))
        part = lines[a : a + r.randrange(1, 40)]
        for _ in range(r.randrange(5)):
            j, x = r.randrange(len(part)), r.random()
            if x < 0.3: del part[j]
            elif x < 0.6: part.insert(j, r.choice(r.choice(whole).split("\n")))
            else:
                c = r.randrange(len(part[j]) + 1)
                part[j] = part[j][:c] + r.choice(marks) + part[j][c + r.randrange(3) :]
            part = part or [""]
        out.append("\n".join(part))
    return out


r = random
if sys.argv[3] == "files":
    r.seed(5)
    write("suite", suite())
    write("docs", docs())
    whole = diffs()
    write("git", whole)
    write("gitmut", damaged(whole))
    sys.exit()

r.seed(int(sys.argv[4]) * 7919)
TOK = ['*','**','***','_','__','~','~~','~~~','^','^^','`','``','```','````','$','$$','{','}','[',']','[[',']]','![','![[','](','(',')','[^','[^a]','[^a]: ','[a]: ','[a]','[a][b]','[a][]','[b]: /u "t"','[B]: <x> \'q\'','|','| ','||',' | ','\\|','\\\\|','\\','\\\\','\\`','<','>','> ','>> ','<!--','-->','--','---','----','-----','- ','-','+ ','* ','1. ','1) ','2. ','10. ','- [ ] ','- [x] ','[ ] ',': ',':','::',':   ','# ','## ','#',' #','=','===','- - -','***\n','___\n','+++','+++\n','---\n','...','..','"',"'",'&amp;','&#65;','&#x41;','&#0;','&copy','&copy;','&','&NotEqualTilde;','<a>','</a>','<a href="b">','<a\n','href=','"b"','/>','<div>','</div>','<pre>','</pre>','<script','<?','?>','<!X','<![CDATA[',']]>','<http://a.b>','<a@b.c>','<ab:','a','b','foo','word ','x','é','ß','\u4e2d','\u3000','\u00a0','\U0001f600','\u201c','ẞ','ﬃ',' ','  ','   ','    ','     ','\t','\t\t',' \t','\n','\n','\n','\n\n','\n\n','\n    ','\n  ','\r\n','\r','  \n','\\\n','\x0b','\x0c','\0','>[!NOTE]\n','> [!tip]\n','|-|\n','|-|-|\n','|:-:|--:|\n','| a | b |\n','|---|---|\n','a|b\n-|-\n','```rust\n','~~~\n','```\n','T\n: D\n','\n\n: ','\n: ','Term\n','.',')','!','?','/','1','0.','title: x\n','<b>','"t")',' "t"','<x y>','(a (b) c)','\\(','\\)','\\[','\\]','\\*','\\$','\\\r\n','\u0301','\x7f']
MINE = ['\ufff9','\U000e0041','\U000e007f','\U0001f3f4','\U0001f3f4\U000e0067\U000e0062\U000e0065\U000e006e\U000e0067\U000e007f','\xad','\0','\u200b','\u3000','\xa0','#','#tag','#a/b','#1e1e2e','#é\u0301x','\\#','&#35;','&num;','&#x23;','##','#foo\\_bar','https://x.com/a','http://localhost:8080/','www.a.b','www.a.b/x(y)','www.','://','https://x/a--b','https://x/it\'s','"https://x.y"','<details>','</details>','<summary>','</summary>','<summary>S</summary>','<br>','<img alt="A b">','<img src="x" ALT=\'q\'>','<script>','</script>','<STYLE>','</style>','<a id="x">','<h2 name="y z">','<!-- c -->','<!--','-->','[[a|]]','[[a|]]\'s','[[a]]','[[a|b]]','*[[x|]]*','|]]','[^n]','[^n]: note\n','\n[^n]: a\n\n    b\n','$x^2$','$$\\frac{a}{b}$$','$$x$$','$\\alpha_i$','$\\bad{','x^2^','H~2~O','a^1^b~2~','^','~','![alt](u.png)','![a](b)','[l](u)','[l](u "t")','<me@x.org>','> [!NOTE]\n','> [!WARNING]\n> ','- [ ] ','- [x] ','---\ntitle: x\n---\n','---\n','+++\na = 1\n+++\n','key: v\n','"a: b": c\n','k:\tv\n','\t','\t','| a | b |\n|---|---|\n','| 中 | b\\|c |\n','|a|\n|-|\n','Term\n: Def\n','# H\n','# H\n','## Setup 1\n','Setup\n===\n','İ','ß','Σ','--','---','...','"',"'",'don\'t','\r','\r\n','  \n','\\\n','```diff\n+a\n-b\n```\n','    code\n','1. ','9. ','10) ','99999999. ','`a`','`#x`','`[^n]`','**b**','_i_','~~s~~','\ufeff','C#','<','&lt;','&amp;']
ALL = TOK + MINE * 2
SETS = [ALL,MINE,
 ['<details>','</details>','<summary>','</summary>','<br>','\n','\n\n','a','\t','#t','- ','> ','|','<p>','</p>',' ','é','<div>','<!--','-->','<script>','</script>','<img alt="x">','<a id="q">'],
 ['---\n','+++\n','...\n','a: b\n','key:\tvalue\n','k = 1\n','"q: r": s\n',' x: y\n','- i\n','# c\n','www.a.b\n','é: 中\n','a :  b\n','\n','\ufeff','\t','~\n','longer_key_than_sixteen: z\n','t: #x\n','\r\n','a:\u3000\n','a: \xa0\n','a\xa0: b\n','\ufff9'],
 ['#','a','b','1','\\','&#35;','&num;',' ','\n','www.x.y','x^2^','`','*','_','-','/','é','\u0301','https://a.b#c','[','](u)','"','中','|','$','\\#'],
 ['https://','http://','www.','a','.','b','/','(',')','[',']','--','---','\'','"','...',' ','\\','&amp;','*','_','~','!','?',',','<','>','é','“','‘','\n','|','x'],
 ['|','a','中','\t',' ','\n','|-|-|\n','|a|b|\n|-|-|\n','<br>','$$x$$','$x$','`c`','**b**','[l](u)','![i](u)','<details>','&#35;','#t','https://a.b','x^2^','\\|','"','👨‍👩‍👧','\ufff9','[[a\\|b]]','[[a\\|]]'],
 ['- ','1. ','> ','  ','    ','\n','\n\n','a','```\n','# h\n','$$x$$','![a](u)','[^n]: ','[^n]','- [ ] ','- [x] ','---\n',': ','T\n','|a|\n|-|\n','<p>\n','> [!TIP]\n','\t','b'],
 ['[[','|]]',']]','x','|','*','**','\'','"','](','[',')','[a]: ','\n','`','$','<a>','--','é','\\','%','^','~',' ','- ','#t'],
]
BASE = read("suite")
REAL = r.sample(read("docs"), 400)


def real():
    t, m = r.choice(REAL), r.choice([200, 600, 1500])
    s = r.randrange(max(1, len(t) - m))
    return t[s : s + m]


def soup():
    T=r.choice(SETS); T=T if r.random()<.5 else r.sample(T,min(len(T),r.choice([3,6,15])))
    return ''.join(r.choice(T) for _ in range(r.randint(1,r.choice([4,8,20,50]))))
def mutate(t=None):
    t=t or (r.choice(BASE) if r.random()<.6 else real())
    if len(t)>1500: i=r.randrange(len(t)-1000); t=t[i:i+1000]
    for _ in range(r.randint(1,6)):
        i=r.randint(0,len(t)); j=min(len(t),i+r.choice([0,0,1,2,5])); t=t[:i]+r.choice(ALL)+t[j:]
    return t
def nest():
    out=''
    for _ in range(r.randint(1,7)):
        out+=''.join(r.choice(['> ','- ','1. ','  ','    ','[^a]: ',': ','* ']) for _ in range(r.choice([0,1,2,3,8])))+soup().replace('\n',' ')+r.choice(['\n','\n','\n\n'])
    return out
def front(): return r.choice(['---\n','+++\n','\ufeff---\n'])+''.join(r.choice(SETS[3]) for _ in range(r.randint(0,8)))+r.choice(['---\n','+++\n','...\n','---',''])+soup()
def deep(): 
    k=r.choice([20,60,200]); return r.choice(['> ','- ','[','*','1. ','<b>'])*k+soup()
cases = []
for _ in range(int(sys.argv[5])):
    t = r.choices([soup, mutate, nest, front, deep], [8, 5, 3, 2, 0.1])[0]()
    x = r.random()
    if x < 0.1: t = t.replace("\n", "\r\n")
    elif x < 0.12: t = t.replace("\n", "\r")
    cases.append(t)
write(f"fuzz{sys.argv[4]}", cases)
if sys.argv[4] == "1":
    write("made_up", [soup() for _ in range(2000)])  # for golden.py: from no one's file
