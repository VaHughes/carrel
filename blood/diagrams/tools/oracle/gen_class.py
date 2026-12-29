import sys,random,subprocess
import os; C=os.environ.get('CASES','cases/')
O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
W=['Idle','a long description here','漢字を','e\u0301x','👨‍👩‍👧 fam','one<br/>two','x\\ny','<b>b</b>','#35;1','a &lt; b','','1','0..*','none','a "q','tail ']
L=['<|--','--|>','*--','--*','o--','--o','-->','<--','--','..','<|..','..|>','..>','<..','()--','--()','<-->','o..','*..','..*','()..','..()']
M=['+int age','-name: String','#List~int~ items','~pack','+run()','+go(int a, List~T~ b) int','$stat','abs()*','st()$ int','+f(a)$','+Map~K,V~ m','<<interface>>','(x)','+(a)','a) b','  +pad  ','x~y~z~w','~List~Map~K,V~~','f() List~int~*','漢字() 値','g(e\u0301)','"q"','a: b','*','$','+','f(a(b)c)d']
def one():
    N=R.randint(1,R.choice([2,4,9,14])); ids=[R.choice(['A','B','Cls','Foo','Long_Name','x-y','p.q','9n','漢'])+str(i) for i in range(N)]
    g=R.random()<.2
    def nm():
        i=R.choice(ids)
        if g and R.random()<.4: i+=R.choice(['~T~','~K~V~'])
        if R.random()<.03: i='`'+i+' '+R.choice(['b','c'])+'`'
        return i
    q=lambda: '"'+R.choice(W).replace('"','')+'"'
    out=[R.choice(['classDiagram','classDiagram-v2'])]
    def rel(tree=None):
        a,b=nm(),nm()
        return a+' '+(q()+' ' if R.random()<.15 else '')+R.choice(L if R.random()<.3 else L[:12])+' '+(q()+' ' if R.random()<.15 else '')+b+(R.choice([' : ',': ',' :'])+R.choice(W) if R.random()<.3 else '')
    def cls(ind=''):
        s=ind+'class '+nm()
        if R.random()<.2: s+='['+q()+']'
        if R.random()<.1: s+=' <<ann>>'
        if R.random()<.1: s+=':::c1'
        if R.random()<.4: s+=' {\n'+''.join(ind+'  '+R.choice(M)+'\n' for _ in range(R.randint(0,3)))+ind+'}'
        return s
    def ns(d):
        s='namespace '+R.choice(['S','T','S.U','V.W.X','x'])+R.choice(['','','["'+R.choice(W).replace('"','')+'"]'])+' {\n'
        for _ in range(R.randint(0,3)):
            r=R.random(); s+=(cls('  ') if r<.7 else 'note "in"' if r<.8 else 'note for '+nm()+' "at"' if r<.9 or d>1 else ns(d+1))+'\n'
        return s+'}'
    k=R.choice([0,.05,.2]); E=R.randint(0,R.choice([1,3,8,16]))
    st=[]
    for _ in range(E): st.append(rel())
    if R.random()<.3 and N>1:
        st=[f'{ids[R.randrange(i)]} {R.choice(L[:12])} {ids[i]}'+(' : '+R.choice(W) if R.random()<.2 else '') for i in range(1,N)]
        for _ in range(R.randint(0,2)): st.append(rel())
    for _ in range(R.randint(0,5)):
        r=R.random()
        st.append(cls() if r<.4 else nm()+' : '+R.choice(M) if r<.6 else '<<svc>> '+nm() if r<.66 else 'note '+q() if r<.7 else 'note for '+nm()+' '+q() if r<.78 else 'click '+nm()+' href "u" "t" _blank' if r<.81 else 'click '+nm()+' call f(a) "t"' if r<.83 else 'link '+nm()+' "u"' if r<.85 else 'callback '+nm()+' "f"' if r<.87 else 'style '+nm()+' fill:#fff' if r<.89 else 'classDef c1 fill:#f00,color:red' if r<.92 else 'cssClass "'+nm()+','+nm()+'" c1' if r<.94 else 'direction '+R.choice(['LR','TB','RL','BT']) if r<.97 else 'S.'+nm()+' --> '+nm())
    if R.random()<k*2:
        for _ in range(R.randint(1,3)): st.append(ns(0))
    if R.random()<.8: R.shuffle(st)
    return '\n'.join(out+['  '+x for x in st])+'\n'
out=[one() for _ in range(n)]
if R.random()<2:
    for i in range(len(out)):
        if R.random()<.02: out[i]='---\nconfig:\n  class:\n    hierarchicalNamespaces: false\n---\n'+out[i]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
