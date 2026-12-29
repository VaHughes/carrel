import sys,random,subprocess
import os; C=os.environ.get('CASES','cases/')
O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
W=['has','a long description here','漢字を','e\u0301x','👨‍👩‍👧 fam','one<br/>two','x\\ny','<b>b</b>','#35;1','a &lt; b','','places','tail ']
E=['A','B','CUSTOMER','ORDER','LINE-ITEM','p.q','漢','x_y','"two words"','n1','one1','Tool','u','man']
L=['||','|o','o|','|{','o{','}|','}o','u','one or more','zero or many','only one','one','1','0+','1+','many(0)','many','many(1)','zero or one']
A=['int id PK','string name','string[] tags "all"','varchar(20) a-b FK, UK "漢 c"','List~int~ x','T? maybe','`odd type` n','*x y PK','string n ""','date d UK','decimal(1,2) e\u0301','a b PK,FK,UK']
def one():
    N=R.randint(1,R.choice([2,4,9,14])); ids=[]
    for i in range(N):
        b=R.choice(E if R.random()<.3 else E[:8]); ids.append(b[:-1]+str(i)+'"' if b[0]=='"' else b+str(i))
    q=lambda: '"'+R.choice(W)+'"'
    nm=lambda: R.choice(ids)
    out=['erDiagram']
    few=R.random()<.85
    def rel(a=None,b=None):
        c=lambda: ' '+R.choice(L[:7] if few or R.random()<.8 else L)
        m=R.choice(['--','--','..','.-','-.']) if few or R.random()<.8 else R.choice([' to ',' optionally to '])
        r=(c()+m+c().strip()) if len(m)==2 else c()+m+c()
        return (a or nm())+(':::c1' if R.random()<.04 else '')+r+' '+(b or nm())+(':::c1,c2' if R.random()<.04 else '')+' : '+(q() if R.random()<.6 else R.choice(['has','x','漢']))
    def ent():
        s=nm()
        if R.random()<.2: s+='['+R.choice([q(),'al','"Al ias"'])+']'
        if R.random()<.1: s+=':::c1'
        if R.random()<.7: s+=' {\n'+''.join('    '+R.choice(A)+'\n' for _ in range(R.randint(0,4)))+'  }'
        return s
    st=[rel() for _ in range(R.randint(0,R.choice([1,3,8,16])))]
    if R.random()<.35 and N>1:
        st=[rel(ids[R.randrange(i)],ids[i]) for i in range(1,N)]+[rel() for _ in range(R.randint(0,2))]
    for _ in range(R.randint(0,6)):
        r=R.random()
        st.append(ent() if r<.75 else 'style '+nm().strip('"')+' fill:#f00,color:red' if r<.8 else 'classDef c1,c2 fill:#fff;' if r<.85 else 'class '+nm().strip('"')+' c1' if r<.9 else 'direction LR' if r<.95 else 'accTitle: t')
    if R.random()<.8: R.shuffle(st)
    return '\n'.join(out+['  '+x for x in st])+'\n'
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
