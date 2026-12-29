import os,random,subprocess,time,sys
O=os.environ['WORK']+'/'
R=random.Random(1); e=lambda n,f: ''.join(f(i) for i in range(n)); T={}
def rnd(n,m,f): return e(m,lambda i:f(R.randrange(n),R.randrange(n)))
def halves(n,m,f): return e(m,lambda i:f(R.randrange(n//2),n//2+R.randrange(n-n//2)))
c=lambda a,b:f' C{a} --> C{b} : uses\n'; r=lambda a,b:f' E{a} ||--o{{ E{b} : has\n'
T['class 200/499 random']='classDiagram\n'+rnd(200,499,c); T['class 125/1270 halves']='classDiagram\n'+halves(125,1270,c)
T['er 200/499 random']='erDiagram\n'+rnd(200,499,r); T['er 125/1270 halves']='erDiagram\n'+halves(125,1270,r)
T['flow LR 19 hubs x20']='graph LR\n'+e(19,lambda i:e(19,lambda j:f' h{i}-->n{i}_{j}\n'))
T['flow LR 199 children']='graph LR\n'+e(199,lambda i:f' r-->n{i}\n')
T['flow LR 200x200']='graph LR\n'+e(200,lambda i:f' a{i}-->b{i*7%200}\n a{i}-->b{(i*13+5)%200}\n')
T['flow TD 200x200']=T['flow LR 200x200'].replace('LR','TD')
T['flow TD 380 rank']='graph TD\n'+e(380,lambda i:f' n{i}\n')
T['flow 300/320 TD']='graph TD\n'+e(299,lambda i:f' n{R.randrange(i+1)}-->n{i+1}[Service {i}]\n')+rnd(300,21,lambda a,b:f' n{a}-->n{b}\n')
T['flow LR 300/320']=T['flow 300/320 TD'].replace('TD','LR')
T['flow art limit']='graph TD\n n0['+'x'*991+']-->n1\n'+e(99,lambda i:f' n{i+1}-->n{i+2}\n')
T['flow 64 subgraphs deep']='graph TD\n'+e(64,lambda i:f'subgraph s{i}\n')+' a-->b\n'+'end\n'*64
T['sequence 120 created']='sequenceDiagram\nA->>B: m\n'+e(100,lambda i:f'create participant C{i}\nA->>C{i}: hi\n')
T['sequence 10/380x70']='sequenceDiagram\n'+e(10,lambda i:f'participant P{i}\n')+('P0->>P1: '+'m'*70+'\n')*380
T['state 400 random']='stateDiagram\n'+rnd(200,450,lambda a,b:f' s{a} --> s{b if b!=a else (a+1)%200}\n')
T['state chain']='stateDiagram\n'+e(480,lambda i:f' s{i} --> s{i+1}\n')
T['gantt 2000']='gantt\n'+e(2000,lambda i:f'a{i}:2024-01-01,9d\n')
T['gantt 1900, days off']='gantt\nexcludes weekends 2024-01-01\n'+e(1700,lambda i:f'a:x{i},2024-01-01,60d\n')
T['mindmap 2000']='mindmap\n r\n'+e(990,lambda i:f'  n{i}\n')
T['mindmap unclosed 64K']='mindmap\n r\n  a[\n'+e(9000,lambda i:'   b c\n')
T['timeline 2000']='timeline\n'+e(1000,lambda i:f'a{i} : b\n'); T['kanban 2000']='kanban\n s\n'+e(1999,lambda i:f'  b{i}\n')
T['git 1000']='gitGraph\n'+'commit\n'*1000; T['journey']='journey\n'+e(999,lambda i:f'a{i}: 5: b\n')
T['tree 2000']='treeView-beta\n'+e(2000,lambda i:f'n{i}\n'); T['packet 1000']='packet\n'+e(1000,lambda i:f'+32: "x{i}"\n')
T['xychart 399']='xychart\nx-axis ['+','.join('a' for _ in range(399))+']\nbar ['+','.join('1' for _ in range(399))+']'
for k,h,l in [('flowchart','graph TD\n','a["b"]:::c\n'),('sequence','sequenceDiagram\n','A->>B: m\n'),('class','classDiagram\n','class A{\n+b()\n}\n'),('er','erDiagram\n','A{\nint b\n}\n'),('state','stateDiagram\n','a : b\n')]: T[k+' 64K parse']=h+l*((65536-len(h))//len(l))
def run(cmd):
    p=subprocess.run([O+'rss']+cmd,capture_output=True,text=True); return p.stdout,int(p.stderr.split()[-1])/1024,p.returncode
print(f"{'':26}{'Rust ms':>9}{'MB':>5}{'Blood ms':>10}{'MB':>5}")
for k,t in T.items():
    if len(sys.argv)>1 and sys.argv[1] not in k: continue
    open(O+'p.hex','w').write(t.encode().hex()+'\n'); a=[];b=[]
    for _ in range(3):
        o,m,s=run([O+'target/release/mermaid-oracle','time',O+'p.hex']); a.append((float(o.split()[0]),m,o.split()[-1]))
        o,m,s=run([O+'blood-dump','time',O+'p.hex',O+'p.out']); x=open(O+'p.out').read().split(); b.append((float(x[0]),m,x[1] if not s else 'CRASH'))
    a=min(a);b=min(b); print(f'{k:26}{a[0]:9.1f}{a[1]:5.0f}{b[0]:10.1f}{b[1]:5.0f}  {a[2][:1]} {b[2]}',flush=True)
