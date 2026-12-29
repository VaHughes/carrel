import sys,random,subprocess
import os; C='cases/'; D='blood-dump'
O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
T=['Hi','load the page','漢字を送る','café e\u0301','a very long message about nothing in particular','','one<br/>two','x\\ny','wrap: this text is long enough to need wrapping somewhere','👨‍👩‍👧 family','nowrap: a b c','#quot;q#quot;','<b>z</b>']
arr=['->>','-->>','->','-->','-x','--x']
def one():
    N=R.randint(1,6); ids=['A','Bob','C3','漢','D-x','long name'][:N]; ids=[i for i in ids if ' ' not in i] or ['A']
    L=[]
    if R.random()<.15: L.append('---\nconfig:\n  sequence:\n    wrap: true\n---')
    L.append('sequenceDiagram')
    if R.random()<.2: L.append('title: '+R.choice(T))
    if R.random()<.3: L.append('autonumber'+R.choice(['',' 5',' 1 0.5',' 10 10',' off',' 1.25 .05']))
    dec=[f'{R.choice(["participant","actor"])} {i}'+R.choice(['',f' as {R.choice(T)}','@{ "type": "database" }','@{ type: queue, alias: Q q }']) for i in ids if R.random()<.7]
    if len(dec)>1 and R.random()<.4:
        k=R.randint(1,len(dec)); L+=['box '+R.choice(['Aqua Group','rgb(1,2,3) x','plain title here','','red','transparent T<br/>U','wrap: a long title for the box to wrap'])]+dec[:k]+['end']+dec[k:]
    else: L+=dec
    made=[0]; act=[]
    def stm(d):
        r=R.random(); a,b=R.choice(ids),R.choice(ids)
        if r<.6:
            m=R.choice(['','','','+','-'])
            if m=='+': act.append(b)
            if m=='-':
                if a in act: act.remove(a)
                else: m=''
            return [f'{a}{R.choice(arr)}{m}{b}: {R.choice(T)}']
        if r<.75: return ['note '+R.choice([f'left of {a}',f'right of {a}',f'over {a}',f'over {a},{b}'])+': '+R.choice(T)]
        if r<.8: act.append(a); return ['activate '+a]
        if r<.85 and made[0]<2:
            made[0]+=1; k=f'N{made[0]}'
            out=[f'create participant {k}'+R.choice(['',' as New one']),f'{a}->>{k}: make']
            if R.random()<.5: out+=[f'{a}->>{k}: again',f'destroy {k}',R.choice([f'{k}-->>{a}: bye',f'{a}--x{k}: kill',f'{a}-x{k}: '])]
            return out
        if d and r<.98:
            k=R.choice(['loop','opt','break','alt','par','critical','rect','par_over']); lab=R.choice(T+['rgb(1,2,3)','red','rgba(1,2,3,.5)'])
            out=[f'{k} {lab}']+body(d-1)
            sep={'alt':'else','par':'and','critical':'option'}.get(k)
            while sep and R.random()<.5: out+=[f'{sep} {R.choice(T)}']+body(d-1)
            return out+['end']
        return [f'{a}->>{b}: x']
    def body(d): return [l for _ in range(R.randint(1,3)) for l in stm(d)]
    for _ in range(R.randint(1,6)): L+=stm(3)
    return '\n'.join(L)+'\n'
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
