"""The cases both dumpers answer: corpus.py REPO REGISTRY. Writes *.hex here,
one hex-encoded text a line. Seeded, so a run can be repeated."""
import glob
import random
import re
import sys

random.seed(20261229)
W, REGISTRY = sys.argv[1:3]
TABLES = W + '/blood/core/src'
def w(name, texts):
    with open(name,'w') as f:
        for t in texts: f.write(t.encode('utf-8').hex()+'\n')
    print(name, len(texts))
# one of every character the width machine names, and what surrounds them
reps=[0x0A,0x0D,0x20,0x23,0x30,0x61,0xAD,0x7F,0x85,0xA0,0x301,0x34F,0x338,0x5D0,0x5DC,0x622,0x627,0x644,0x64B,0x6B5,0x605,0x76A,0x8A6,0x8C7,0x94D,0x915,0x93F,0xE01,0xE33,0xE49,
 0x1100,0x1161,0x11A8,0x1160,0xAC00,0xAC01,0x1780,0x17D2,0x17D8,0x180B,0x1A10,0x1A15,0x1A17,0x200B,0x200D,0x2018,0x201C,0x2010,0x2014,0x2060,0x2028,0x20E3,0x231A,0x2D31,0x2D6F,0x2D7F,0x263A,0x2764,0x3042,0x3164,0xA4F8,0xA4FC,0xFE00,0xFE01,0xFE0E,0xFE0F,0xFF9E,0xFF76,
 0x10C03,0x10C32,0x11131+2,0x16D63,0x16D67,0x16D68,0x16D69,0x1F1E6,0x1F1FF,0x1F3F4,0x1F3FB,0x1F44B,0x1F468,0x1F600,0xE0030,0xE0061,0xE007A,0xE007F,0xE0100,0x110BD]
R=[chr(c) for c in reps]
print('reps',len(R))
w('pairs3.hex',[a+b for a in R for b in R]+[a+b+c for a in R for b in R for c in R])
# a code point of every line-break class, and every combination of the crates' tables
src=open(TABLES+'/linebreak_tables.blood').read(), open(TABLES+'/grapheme_tables.blood').read(), open(TABLES+'/width_tables.blood').read()
def table(s,n):
    m=re.search(n+r': \[u\d+; \d+\] = \[(.*?)\]',s,re.S); return [int(x) for x in m[1].replace(',',' ').split()]
def trie(s,p):
    r,m,l=table(s,p+'_ROOT'),table(s,p+'_MID'),table(s,p+'_LEAF')
    return lambda c: l[m[r[c>>12]*64+(c>>6&63)]*64+(c&63)]
f=[trie(src[0],'CLASS'),trie(src[1],'PROPS'),trie(src[2],'PROPS')]
seen={}
for c in range(0x110000):
    if 0xD800<=c<0xE000: continue
    k=tuple(g(c) for g in f); seen.setdefault(k,[]).append(c)
print('combinations',len(seen))
kinds=[[chr(c) for c in v] for v in seen.values()]
firsts=[v[0] for v in kinds]
cls={}
for v in seen.values():
    cls.setdefault(f[0](v[0]),chr(v[-1]))
C=list(cls.values()); print('classes',len(C))
w('classes3.hex',[a+b for a in firsts for b in firsts]+[a+b+c for a in C for b in C for c in C])
def rnd(): return random.choice(random.choice(kinds))
mix=[]
for _ in range(150000): mix.append(''.join(random.choice(R) for _ in range(random.randint(4,12))))
for _ in range(150000): mix.append(''.join(rnd() for _ in range(random.randint(2,16))))
em=[chr(c) for c in [0x1F468,0x1F469,0x1F467,0x200D,0x200D,0x200D,0xFE0F,0xFE0F,0xFE0E,0x1F3FB,0x1F3FF,0x2764,0x1F1E6,0x1F1EF,0x1F1F5,0x20E3,0x31,0x23,0x1F3F4,0xE0067,0xE0062,0xE0065,0xE006E,0xE007F,0xE0031,0x26F9,0x2640]]
for _ in range(100000): mix.append(''.join(random.choice(em) for _ in range(random.randint(3,14))))
# tag sequences of every length around the ones that count, and flags after joiners
Z,CANCEL,RI='\u200D','\U000E007F','\U0001F1E6'
tagged=lambda t: ''.join(chr(0xE0000+ord(c)) for c in t)
tags=['abcdefgh'[:n] for n in range(9)]
for a in range(8):
    for d in range(5): tags += ['abcdefgh'[:a]+'12345'[:d], '12345'[:d]+'abcdefgh'[:a]]
for t in dict.fromkeys(tags):
    for base in ('\U0001F3F4','\U0001F600','x','\u2764'):
        for tail in ('',Z+'\U0001F468',Z+'\u2764\uFE0F',Z+'\U0001F1E6\U0001F1E7',Z+'1\uFE0F\u20E3','\uFE0F'): mix.append(base+tagged(t)+CANCEL+tail)
for n in range(1,8):
    for tail in ('',Z,Z+'\U0001F468',Z+RI,Z+RI*2,Z+RI*3,Z+RI*4,Z+'\U0001F468'+Z+RI*n):
        for pre in ('','\u0600','\U0001F468'+Z): mix.append(pre+RI*n+tail)
w('mix.hex',mix)
# the crates' own test strings: the official grapheme tests, the width crate's, and every emoji
def literals(path, pattern):
    found=re.findall(pattern, open(path).read())
    return [re.sub(r'\\u\{([0-9a-fA-F]+)\}|\\([nrt0])', lambda m: chr(int(m[1],16)) if m[1] else {'n':'\n','r':'\r','t':'\t','0':'\0'}[m[2]], x) for x in found]
seg=open(REGISTRY+'/unicode-segmentation-1.13.3/tests/testdata/mod.rs').read()
open('seg.txt','w').write(seg[seg.index('TEST_SAME'):seg.index('TEST_WORD')])
crate=literals('seg.txt', r'\("((?:[^"\\]|\\.)*)"')
crate+=literals(REGISTRY+'/unicode-width-0.2.2/tests/tests.rs', r'assert_width!\(\s*"((?:[^"\\]|\\.)*)"')
w('crates.hex',crate)
emoji=[]
for l in open(REGISTRY+'/unicode-width-0.2.2/tests/emoji-test.txt'):
    if l[0] not in '#\n': emoji.append(''.join(chr(int(c,16)) for c in l.split(';')[0].split()))
w('emoji.hex',emoji)
# prose for the rows
P=["a","the","quick","brown","antidisestablishmentarianism","documentation","international","(readable),","maintainer's"," "," "," ","  ","\n","日","本語","한국어","ｶﾞ","中文字符，","。","「引用」","e\u0301","n\u0303\u0323","\U0001F468\u200D\U0001F469\u200D\U0001F467","🇯🇵","🇯🇵🇫🇷🇩","❤\uFE0F","1\uFE0F\u20E3","👋🏽","\U0001F3F4\U000E0067\U000E0062\U000E0065\U000E006E\U000E0067\U000E007F","—","\u2014  \u2014","\n    ","\n        ","\u00AD","Donau\u00ADdampf\u00ADschiff","super\u00ADcali\u00ADfragilistic","Donaudampfschifffahrtsgesellschaft","Überraschung","السلام عليكم","لا إله","ภาษาไทยไม่มีช่องว่าง","हिन्दी","ក្រុមហ៊ុន","\r\n","\r","\t","\u2028","\u0085","\u000B","\u00A0","\u200B","\u2060","-v","--flag","well-known","src/main/very/long/path","https://example.com/a/b?c=d&e=f","3f2a9c4e8b7d6a5f4e3d2c1b0a9f8e7d6c5b4a39","( x )","\u00AB guillemets \u00BB","100%","$5.00","12:30","key: value","tags: one two three","\u0000","\u200D","\uFE0F","\u0301","\u202Ertl\u202C","\u3000","\u3164"]
rows=['', ' ', '\n', '\r\n', '   ', '日', '\u00AD', '\u0301']
for i in range(700): rows.append(''.join(random.choice(P) for _ in range(random.randint(1,40))))
for i in range(200): rows.append(' '.join(random.choice(P) for _ in range(random.randint(4,40))))
rows += ['x'*400, '日'*150, 'e\u0301'*150, 'a\u00AD'*150, '\U0001F468\u200D\U0001F469\u200D\U0001F467'*60, 'ภาษาไทย'*30, 'a'+'\u0301'*300+'b', ('word'*30+' ')*3, 'title: '+'one two '*20+'\nid: x\n  - nested thing\n'+'k'*40+': v v v v v v v\n']
docs=[]
for p in sorted(glob.glob(W+'/*.md')+glob.glob(W+'/docs/*.md')+glob.glob(W+'/crates/carrel/tests/corpus/*.md')):
    docs += [q for q in re.split(r'\n\n+', open(p).read()) if q.strip() and len(q)<3000]
random.shuffle(docs); print('paragraphs',len(docs))
rows += docs[:300]
# words at the end of the farthest the layout looks for one
for k in range(255,300):
    for word in ('documentation','Donaudampfschifffahrtsgesellschaft'):
        n=k-len(word)
        rows += ['a '+word+')'*n+' b c', 'a ('+word+'.'*(n-1)+' b', ')'*n+word+' b', 'x '+'('*n+word+' b', '\u00e9'*(n//2)+word+' b']
w('rows.hex',rows)
w('docs.hex',docs+rows)
w('cols.hex',[t for t in rows if len(t.encode())<1500]+random.sample(mix,6000))
big=[]
for u in ['a ','xy\u00AD','日本 ','word\u2014','documentation \u00AD']:
    for n in (65530,65536,70000,200000):
        k=u*(n//len(u.encode())+1); big.append(k)
big.append('a '*32767+'xx\u00ADyy zz\n'); big.append('x'*140000); big.append(''.join(random.choice(P) for _ in range(60000)))
w('chunks.hex',big)
