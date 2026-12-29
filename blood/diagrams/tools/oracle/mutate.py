# mutate.py KIND COUNT SEED: mutated corpus cases of a kind -> cases/mut.hex + rust answers
import sys,random,re,subprocess
import os; C='cases/'; D='blood-dump'
O=os.environ['WORK']+'/'
sys.argv,av=['x'],sys.argv
exec(open(os.path.dirname(os.path.abspath(__file__))+'/compare.py').read().split('ks=[')[0].replace("a=sys.argv[1:]","a=['crates']"))
k,n,seed=av[1],int(av[2]),int(av[3]); R=random.Random(seed)
drawn=[t for t,r in zip(src,rust) if kind(t)==k and r[0]=='A' and len(t)<3000]
every=[t for t in src if kind(t)==k and len(t)<3000]
bits=['漢字','é','e\u0301','👨‍👩‍👧','\u200b','"','`','[',']','(',')','{','}','|','-->','---','-.->','==>','&','&amp;','#35;','#quot;','<br/>','<b>x</b>',';','\n','\n\n','%% c\n',':',':::','@','~','x','o','<','>','end','end\n','subgraph a','A','1','0','  ','\t','\\n','\u00a0','ß','İ','*','**b**','$','%','/','\\','.',',','--','==','_','=','+','#','"a b"',"'"]
def words(t): return re.findall(r'\w+|\s+|[^\w\s]+',t)
def mutate(t):
    for _ in range(R.choice([1,1,1,2,3])):
        op=R.randrange(9); ls=t.split('\n'); i=R.randrange(len(t)+1)
        if op==0: t=t[:i]+R.choice(bits)+t[i:]
        elif op==1: t=t[:i]+t[i+R.randint(1,3):]
        elif op==2 and len(ls)>1: j=R.randrange(1,len(ls)); del ls[j]; t='\n'.join(ls)
        elif op==3 and len(ls)>1: j=R.randrange(1,len(ls)); ls.insert(R.randrange(1,len(ls)+1),ls[j]); t='\n'.join(ls)
        elif op==4: o=R.choice(every).split('\n'); ls.insert(R.randrange(1,len(ls)+1),R.choice(o)); t='\n'.join(ls)
        elif op==5: t=t[:i]
        elif op==6 and len(ls)>2: j,m=R.randrange(1,len(ls)),R.randrange(1,len(ls)); ls[j],ls[m]=ls[m],ls[j]; t='\n'.join(ls)
        elif op==7:
            w=words(t)
            if len(w)>2: j=R.randrange(len(w)); w[j]=R.choice(words(R.choice(every))); t=''.join(w)
        else:
            w=words(t)
            if len(w)>2: j,m=R.randrange(len(w)),R.randrange(len(w)); w[j]=w[m]; t=''.join(w)
    return t
out=[mutate(R.choice(drawn if R.random()<.85 else every)) for _ in range(n)]
open(O+C+'mut.hex','w').write(''.join(t.encode('utf8').hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'mut.hex'],capture_output=True,text=True)
open(O+C+'mut.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:],len(out),len(r.stdout.split('\n'))-1)
