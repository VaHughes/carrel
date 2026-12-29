import sys,random,subprocess
import os; C='cases/'; D='blood-dump'
O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
W=['Idle','a long description here','漢字を','e\u0301x','👨‍👩‍👧 fam','one<br/>two','x\\ny','<b>b</b>','#35;1','a < b','']
def one():
    N=R.randint(1,9); ids=[f's{i}' for i in range(N)]+['[*]','[*]']; used=[0]
    L=[R.choice(['stateDiagram','stateDiagram-v2'])]
    def body(ids,d,top):
        out=[]
        if R.random()<.25: out.append('direction '+R.choice(['LR','RL','TB','BT']))
        for _ in range(R.randint(1,5)):
            r=R.random(); a,b=R.choice(ids),R.choice(ids)
            if r<.5: out.append(f'{a} --> {b}'+R.choice(['','',f' : {R.choice(W)}']))
            elif r<.6: out.append(f'{R.choice(ids)} : {R.choice(W)}')
            elif r<.68: out.append(f'state "{R.choice(W)}" as {a}' if a!='[*]' else a)
            elif r<.75: used[0]+=1; k=f'k{used[0]}'; m=R.choice(['fork','join','choice']); out+= [f'state {k} '+R.choice(['<<%s>>','[[%s]]'])%m, f'{a} --> {k}',f'{k} --> {b}',f'{k} --> {R.choice(ids)}']
            elif r<.82 and a!='[*]':
                p=R.choice(['left','right']); out+= [f'note {p} of {a} : {R.choice(W)}'] if R.random()<.5 else [f'note {p} of {a}','  '+R.choice(W),'  second','end note']
            elif r<.95 and d:
                used[0]+=1; k=f'C{used[0]}'; inner=[f'{k}_{i}' for i in range(R.randint(1,4))]+['[*]']
                h=R.choice([f'state {k} {{',f'state "{R.choice(W)}" as {k} {{'])
                out+=[h]+body(inner if R.random()<.85 else inner+ids[:1],d-1,False)
                while R.random()<.35: out+=['--']+body(inner if R.random()<.5 else [i+'z' for i in inner[:-1]]+['[*]'],d-1,False)
                out.append('}')
                if R.random()<.7: out.append(R.choice([f'{a} --> {k}',f'{k} --> {a}']))
            else: out.append(a)
        return out
    L+=body(ids,3,True)
    if R.random()<.1: L+=['classDef hot fill:#f00,color:red','class s0,s1 hot','style s2 fill:#fff']
    return '\n'.join(L)+'\n'
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
