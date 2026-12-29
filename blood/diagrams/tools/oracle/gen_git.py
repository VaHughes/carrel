import sys,random,subprocess,os
C=os.environ.get('CASES','cases/'); O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
W=['has','a long description here that goes on','漢字を','e\u0301x','👨‍👩‍👧 fam','a<br/>b','<b>b</b>','#35;1','a &lt; b','','two  sp','%% in','a: b',"it's",'back\\\\sl','q\\"q','\\n','x'*85]
B=['main','dev','feature/x','rel-1.2','a_b','fix-','"q b"',"'漢'",'dev','dev']
p=lambda x: R.random()<x
def one():
    odd=R.choice([0,0,.05,.3]); ids=['c0','c1','c2','漢','a b','c3']; bs=['main']; used=[]
    def qs(s): return ('"%s"' if p(.8) or "'" in s else "'%s'")%s
    def w(): return R.choice(W if p(.3) else W[:3])
    out=[R.choice(['gitGraph']*6+['gitGraph:','gitGraph TB:','gitGraph BT:','gitGraph LR :','gitGraph LR','gitGraph %% c','gitGraphs','gitGraph: commit','gitGraph TB: commit id: "h"','gitGraph TBx:'] if p(max(odd,.2)) else ['gitGraph'])]
    if p(.15): out.append(R.choice(['title T 漢','accTitle: t  two','accDescr: d','accDescr {\n a\n  b\n}','title','accDescr {']))
    for i in range(R.randint(0,14)):
        r=R.random(); nm=lambda: R.choice(bs) if p(.93) else R.choice(B)
        if r<.45 or i==0:
            a=[]
            if p(.5):
                k=f'c{i}' if p(.9) else R.choice(ids); used.append(k); a.append('id:'+R.choice(['',' '])+qs(k))
            if p(.25): a.append(('msg: ' if p(.6) else '')+qs(w()))
            if p(.3): a+= ['tag: '+qs(w()) for _ in range(R.randint(1,2))]
            if p(.3): a.append('type: '+R.choice(['NORMAL','REVERSE','HIGHLIGHT'] if p(1-odd) else ['MERGE','reverse','']))
            R.shuffle(a); s='commit'+(' ' if p(.95) else '')+R.choice([' ',' ','  ','']).join(a) if p(odd) else ' '.join(['commit']+a)
        elif r<.62:
            b=f'b{i}' if p(.7) else R.choice(B); s='branch '+b
            if p(.25): s+=' order: '+R.choice(['0','1','2','3','10'] if p(1-odd) else ['01','-1','x','','99999999999999999999'])
            bs.append(b)
        elif r<.78: s=R.choice(['checkout ','switch '])+nm()
        elif r<.9:
            s='merge '+nm()
            if p(.3): s+=' id: '+qs(f'm{i}' if p(.9) else ''); used.append(f'm{i}')
            if p(.3): s+=' tag: '+qs(w())
            if p(.2): s+=' type: '+R.choice(['NORMAL','REVERSE','HIGHLIGHT'])
        elif r<.97:
            s='cherry-pick id: '+qs(R.choice(used or ['c0']))
            if p(.3): s+=' tag: '+qs(R.choice(['','v1']))
            if p(.3): s+=' parent: '+qs(R.choice(used or ['c0']))
        else: s=R.choice(['%% c','','  '])
        if p(odd): s=R.choice([': x','commit:','commit "a','nope','title late','commit %% c','commit x','branch','branch a b','merge main x','checkout','commit msg:"a"id:"b"',s+' %% c',s+' x','commit "a" "b"'])
        out.append(('  ' if p(.7) else '')+s)
    t='\n'.join(out)+('\n' if p(.8) else '')
    if p(.1): t='---\nconfig:\n  gitGraph:\n    '+R.choice(['mainBranchName: trunk','mainBranchOrder: 2','seed: 5','seed: 123456789','seed: 0','mainBranchName: "a b"'])+'\n---\n'+t
    return t
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
