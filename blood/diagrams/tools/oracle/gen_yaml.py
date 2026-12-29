import sys,random,subprocess
import os; C='cases/'; D='blood-dump'
O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
seeds=['title: A\nconfig:\n  theme: dark\n  flowchart:\n    inheritDir: true\n','config: {flowchart: {htmlLabels: false}, theme: base}\n','title: "a \\"b\\" c"\nconfig:\n  sequence:\n    wrap: true\n','# c\ntitle: >-\n  folded\n  text\nconfig:\n  look: neo # x\n  layout: dagre\n','title: |\n  x\n   y\nconfig:\n  htmlLabels: false\n  wrap: yes\n',"title: 'it''s'\nconfig:\n  flowchart: {inheritDir: true}\n",'a:\n- 1\n- b: 2\n  c: [x, "y", {z: 1}]\n- - 3\n  - 4\nconfig:\n  flowchart:\n    inheritDir: true\n','? a\n: b\nconfig:\n    fontSize: 0x10\n    n: 1.5e3\n    t: ~\n']
bits=[' ','  ','\n','\t',':',': ','- ','#',' #','"',"'",'{','}','[',']',',','|','>','?','&a','*a','!t','%','@','`','...','---','a','1','null','true','.5','\\','é','漢']
tail='---\nflowchart LR\n subgraph s\n a["x <b>y</b> &lt;z"]-->b\n end\n'
def mut(t):
    for _ in range(R.choice([1,1,2,3])):
        i=R.randrange(len(t)+1); r=R.random(); L=t.split('\n')
        if r<.5: t=t[:i]+R.choice(bits)+t[i:]
        elif r<.75: t=t[:i]+t[i+R.randint(1,3):]
        elif r<.85 and len(L)>2: j=R.randrange(len(L)-1); del L[j]; t='\n'.join(L)
        elif len(L)>2: j=R.randrange(len(L)-1); L.insert(R.randrange(len(L)),R.choice(['',' ','  '])+L[j].strip()); t='\n'.join(L)
    return t
out=['---\n'+mut(R.choice(seeds))+tail for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
