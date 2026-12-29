import random,sys
r=random.Random(int(sys.argv[2])); out=[]
WORDS=['a','b','hello','the reader',' ','  ','日本語','한글','ｶﾞ','ﾟ','é','e\u0301','⚠️','❤️','⚠','👨‍👩‍👧‍👦','🎉','🇯🇵','👍🏽','1️⃣','\u200b','\u00ad','\t','\n','x\u0007y','\u202e','│','─','█','नमस्ते','ก็','\ufe0f','a\ufe0f','🏴\U000e0067\U000e0062\U000e0065\U000e006e\U000e0067\U000e007f','☺️ok','—','“q”','ﷺ','\r\n','Ａ']
def style():
    def c(): 
        k=r.random()
        return '-' if k<.45 else 'r' if k<.55 else 'n%d'%r.randrange(16) if k<.7 else 'i%d'%r.randrange(256) if k<.8 else '#%06x'%r.choice([0,0xffffff,0x7aa874,r.randrange(1<<24)])
    m=lambda p:0 if r.random()<p else r.choice([1,2,4,8,64,256,3,5,9,72,511,r.randrange(512)])
    return f"{c()},{c()},{c() if r.random()<.15 else '-'},{m(.5)},{m(.85)}"
def text(n): return ''.join(r.choice(WORDS) for _ in range(r.randrange(1,n)))
def scene(rows,cols,k):
    ops=[]
    for _ in range(k):
        q=r.random(); x=r.randrange(cols+2); y=r.randrange(rows+1)
        if q<.62: ops.append(f"S {x if r.random()<.6 else 0} {y} {r.choice([cols,200,5,0,70000])} {style()} {text(14).encode().hex()}")
        elif q<.85: ops.append(f"T {x} {y} {r.randrange(cols+3)} {r.randrange(4)} {style()}")
        elif q<.89: ops.append(f"C {x} {y} {r.choice([w for w in WORDS if w not in(chr(9),chr(10),chr(0xad))]).encode().hex()}")
        elif q<.94: ops.append(f"D {x} {y} {r.choice(['s','a','1','2','3'])}")
        else: ops.append(f"L {x} {y} {r.randrange(1,12)} {('https://e.org/%d'%r.randrange(3)).encode().hex()}")
    return ops
n=0
for run in range(int(sys.argv[3])):
    cols,rows=r.choice([(1,1),(2,2),(10,4),(20,6),(40,10),(76,20),(120,30)]); out.append(f"N {cols} {rows}")
    base=scene(rows,cols,r.randrange(1,14))
    for f in range(r.randrange(2,9)):
        k=r.random()
        if k<.12: cols,rows=max(1,cols+r.randrange(-9,10)),max(1,rows+r.randrange(-3,4)); out.append(f"R {cols} {rows}")
        elif k<.17: out.append('X')
        k=r.random()
        if k<.2: pass
        elif k<.6: base=[o for o in base if r.random()<.85]+scene(rows,cols,r.randrange(0,4))
        elif k<.8: base=[' '.join(o.split(' ')[:2]+[str((int(o.split(' ')[2])+1)%rows)]+o.split(' ')[3:]) for o in base]
        else: base=scene(rows,cols,r.randrange(0,14))
        out+=base+['E']; n+=1
open(sys.argv[1],'w').write('\n'.join(out)+'\n'); print(n)
