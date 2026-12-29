import random,subprocess
random.seed(20261229)
def oracle(rows):
    r=subprocess.run(['./target/release/hyphen-oracle','words'],input=''.join(f'{l}\t{w}\n' for l,w in rows),capture_output=True,text=True,check=True).stdout
    return r.split('\n')[:-1]
rows=[tuple(x.rstrip('\n').split('\t')) for x in open('words.tsv',encoding='utf-8',newline='\n')]
res=open('words.rust').read().split('\n')
ok=lambda w: len(w)<=64 and all(c.isprintable() or c=='\u00a0' or c=='\u202f' for c in w) and '"##' not in w and '‧' not in w and ' ' not in w
by={}
kinds=open('kinds.txt').read().split('\n')
for (l,w),r,kind in zip(rows,res,kinds):
    if not ok(w): continue
    f=r.split('|'); d=f[1].count(':')
    whole=f[0]==f'0-{len(w.encode())}'
    k='reject' if f[0]=='x' else ('whole-long' if len(w)>40 and d else 'whole-na' if whole and d>=2 and not w.isascii() else 'whole' if whole and d>=2 else 'none' if whole and len(w)>5 and not d else 'inside' if not whole and d else 'other')
    if k in('whole','whole-na','none','inside','reject') and kind!=('real' if k!='inside' else 'decorated') and not(k=='reject' and kind=='decorated'): k='generated' if d and whole else 'other'
    by.setdefault(l,{}).setdefault(k,[]).append(w)
exc={'en':'as-so-ciate as-so-ciates dec-li-na-tion oblig-a-tory phil-an-thropic present presents project projects reci-procity re-cog-ni-zance ref-or-ma-tion ret-ri-bu-tion ta-ble'.replace('-','').split(),'pt':['hardware','software'],'nl':['bestuurslagen'],'pl':['przynajmniej']}
P='../../../../crates/carrel-core/src/hyphen/hyph-'
for l,f in dict(en='en-us',pt='pt',nl='nl',nb='nb',pl='pl').items():
    exc[l]=[w.replace('-','') for x in open(P+f+'.hyp.txt',encoding='utf-8') if not x.startswith('%') for w in x.split()]
names='English German French Spanish Italian Portuguese Dutch Danish Norwegian Polish'.split()
out=['''// Generated from the Rust `hyphen` module's answers. Do not edit.
//
// One case a line. `x` marks content with no divisible word; in the rest the
// word is between `[` and `]`, with `‧` at every division.
namespace hyphen
''']
total=0
for l,n in zip('en de fr es it pt nl da nb pl'.split(),names):
    pick=[]
    for k,c in [('whole',40),('whole-na',40 if l!='en' else 0),('whole-long',6),('generated',10),('none',12),('inside',25),('reject',25)]:
        v=[w for w in by[l].get(k,[]) if '[' not in w and ']' not in w]; pick+=random.sample(v,min(c,len(v)))
    pick+=exc.get(l,[]); pick=list(dict.fromkeys(pick))
    a=oracle([(l,w) for w in pick]); lines=[]
    slices=[]
    for w,r in zip(pick,a):
        f=r.split('|')[0]
        if f=='x': slices.append(None); continue
        s,e=map(int,f.split('-')); slices.append((s,e))
    ws=[(l,w.encode()[s[0]:s[1]].decode()) for w,s in zip(pick,slices) if s]
    d=iter(oracle(ws))
    for w,s in zip(pick,slices):
        if not s: lines.append('x '+w); continue
        b=w.encode(); word=b[s[0]:s[1]]; cuts=[int(x.split(':')[1]) for x in next(d).split('|')[1].split(',') if x]
        o=b'';p=0
        for c in cuts: o+=word[p:c]+'‧'.encode(); p=c
        lines.append((b[:s[0]]+b'['+o+word[p:]+b']'+b[s[1]:]).decode())
    total+=len(lines)
    out.append(f'\npriv const GOLDEN_{n.upper()}: str = r##"'+'\n'.join(lines)+'"##\n')
out.append('''
priv fn golden(language: Hyphenation) -> str {
    match language {
        .Off => "",
'''+''.join(f'        .{n} => GOLDEN_{n.upper()},\n' for n in names)+'    }\n}\n')
open(B:='../../src/golden_tests.blood','w',encoding='utf-8').write(''.join(out))
print(total)
