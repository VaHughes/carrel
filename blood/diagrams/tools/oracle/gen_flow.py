import sys,random,subprocess
import os; C='cases/'; D='blood-dump'
O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
words=['Start','load','a','漢字','日本語ラベル','café','e\u0301x','👨‍👩‍👧 fam','a long label of several words','x y','one<br/>two','l1<br>l2<br>a much longer third line','','42','&amp; co','#9829;','**bold**','tab\\nline']
shapes=['[%s]','(%s)','((%s))','{%s}','{{%s}}','[[%s]]','[(%s)]','([%s])','(((%s)))','>%s]','[/%s/]','[\\%s\\]','[/%s\\]','[\\%s/]','(-%s-)']
arr=['-->','---','-.->','==>','-.-','===','--->','---->','-..->','====>']
data=['rect','diamond','docs','fork','join','choice','sm-circ','fr-circ','hex','flag','datastore','lean-r','trap-t','cyl','stadium','procs']
def lab():
    w=R.choice(words); return '"%s"'%w if w else '" "'
def one():
    N=R.randint(1,R.choice([4,8,14,24])); E=R.randint(0,int(N*R.choice([1,1.5,2.2]))); ids=[f'n{i}' if R.random()<.8 else f'N-{i}.x' for i in range(N)]
    L=[R.choice(['flowchart','graph'])+' '+R.choice(['TD','TB','LR','RL','BT'])]
    def ref(i):
        r=R.random()
        if r<.35: return i+R.choice(shapes)%lab()
        if r<.4: return i+'@{ shape: %s, label: %s }'%(R.choice(data),lab())
        return i
    def edge():
        a=ref(R.choice(ids)); b=ref(R.choice(ids)); x=R.choice(arr); r=R.random()
        if r<.3: x+='|%s|'%lab()
        elif r<.4: x={'-->':'-- %s -->','==>':'== %s ==>','-.->':'-. %s .->'}.get(x,'-- %s ---')%R.choice(['yes','no way','漢 字','a b c d'])
        s=f'{a} {x} {b}'
        if R.random()<.15: s+=f' {R.choice(arr)} {ref(R.choice(ids))}'
        if R.random()<.08: s=f'{a} & {ref(R.choice(ids))} {x} {b} & {ref(R.choice(ids))}'
        return s
    body=[edge() for _ in range(E)]+[ref(i) for i in ids if R.random()<.3]
    R.shuffle(body)
    def nest(b,d):
        if d==0 or len(b)<2 or R.random()<.35: return b
        i=R.randrange(len(b)); j=R.randrange(i,len(b))+1; g=R.choice(['s%d','S%d [Group %d]','"a title %d"','g%d["漢字 grp"]'])
        k=R.randrange(100); g=g.replace('%d',str(k))
        inner=nest(b[i:j],d-1)
        if R.random()<.35: inner=['direction '+R.choice(['LR','RL','TB','BT'])]+inner
        return b[:i]+['subgraph '+g]+inner+['end']+nest(b[j:],d-1)
    L+=nest(body,R.choice([0,0,1,2,3]))
    if R.random()<.1: L.insert(0,'---\ntitle: T\nconfig:\n  flowchart:\n    inheritDir: true\n---')
    return '\n'.join('  '+l if q else l for q,l in enumerate(L))+'\n'
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
