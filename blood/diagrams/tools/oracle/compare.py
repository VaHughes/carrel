# compare.py SET [KIND] [-v N]: runs the Blood dumper on cases/SET.hex and compares with cases/SET.rust
import sys,subprocess,re,collections
import os; C='cases/'; D='blood-dump'
O=os.environ['WORK']+'/'
a=sys.argv[1:]; n=0
if '-v' in a: i=a.index('-v'); n=int(a[i+1]); del a[i:i+2]
s=a[0]; want=set(a[1:])
src=[bytes.fromhex(l).decode('utf8','replace') for l in open(O+C+f'{s}.hex').read().split('\n')[:-1]]
rust=open(O+C+f'{s}.rust').read().split('\n')[:-1]
assert len(src)==len(rust),(len(src),len(rust))
KN='flowchart sequenceDiagram classDiagram stateDiagram erDiagram gantt journey mindmap timeline gitGraph kanban packet packet-beta xychart xychart-beta treeView-beta treeView pie requirementDiagram C4Context sankey-beta block-beta quadrantChart architecture-beta'.split()
def kind(t):
    t=re.sub(r'^\s*---\n.*?\n\s*---\s*\n','',t,flags=re.S); t=re.sub(r'%%\{.*?\}%%','',t,flags=re.S)
    for l in t.split('\n'):
        l=l.strip()
        if l and not l.startswith('%%'):
            m=re.match(r'[A-Za-z][\w-]*',l); k=m.group(0) if m else '?'
            k={'graph':'flowchart','swimlane-beta':'flowchart','flowchart-elk':'flowchart','classDiagram-v2':'classDiagram','stateDiagram-v2':'stateDiagram'}.get(k.split('-v2')[0],k.split('-v2')[0])
            return k if k in KN else '?'
    return '?'
ks=[kind(t) for t in src]
idx=[i for i in range(len(src)) if not want or ks[i] in want]
open(O+C+'run.hex','w').write(''.join(src[i].encode('utf8').hex()+'\n' for i in idx))
r=subprocess.run(['timeout','900',O+D,'art',O+C+'run.hex',O+C+'run.blood'],capture_output=True,text=True)
if r.returncode: print('dumper',r.returncode,r.stderr[-1500:]); sys.exit(1)
out=open(O+C+'run.blood').read().split('\n')[:-1]
c=collections.defaultdict(collections.Counter)
def sh(x): return x if x[0]!='A' else bytes.fromhex(x[1:]).decode('utf8')
for j,i in enumerate(idx):
    w,g=rust[i],out[j]
    if w=='P': w='-'
    ok=w==g
    c[ks[i]]['same art' if ok and w[0]=='A' else 'same refusal' if ok else f'{w[0]}->{g[0]}']+=1
    if not ok and n>0:
        n-=1; print(f'=== {i} {ks[i]}\n{src[i][:1500]}\n--- rust\n{sh(w)[:2500]}\n--- blood\n{sh(g)[:2500]}')
for k in sorted(c): print(k,dict(c[k]),sum(c[k].values()))
open(O+C+'bad.hex','w').write(''.join(src[i].encode('utf8').hex()+'\n' for j,i in enumerate(idx) if out[j]!=('-' if rust[i]=='P' else rust[i])))
open(O+C+'bad.blood','w').write(''.join(out[j]+'\n' for j,i in enumerate(idx) if out[j]!=('-' if rust[i]=='P' else rust[i])))
