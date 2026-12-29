import random,subprocess,sys,os
C='cases/'; O=os.environ['WORK']+'/'
n,seed=int(sys.argv[1]),int(sys.argv[2]); R=random.Random(seed)
bits=['<','>','</','<!','<!--','-->','<?','<!doctype html>','<b>','</b>','<br>','<br/>','<BR />','<i','<a href="x">','</a>','<script>','</script>','<style>','</style>','<svg>','</svg>','<img src=x onerror=y>','<p title="漢">','&lt;','&amp','&#35;','&#x6f22;','&','#quot;','#9829;','漢','漢字','é','e\u0301','👨‍👩‍👧','🇺🇸','\u200b','\u202e','\u00a0','ß','İ','ﬂ','a','word','two words',' ','**b**','*i*','`c`','_u_','~g~','$$x$$','\\n','1.','- ','/','\\',"'",'.','=','+','%','%%','@','^','ｶﾞ','\u0e01\u0e33','ا','\ufeff','x'*50]
def L(k=8): return ''.join(R.choice(bits) for _ in range(R.randint(1,k)))
def q(): return L().replace('"',"'")
F=[lambda:f'graph {R.choice(["TD","LR"])}\n a["{q()}"] -->|"{q()}"| b["`{q()}`"]\n subgraph s["{q()}"]\n c{{"{q()}"}}\n end\n b-->c\n',
 lambda:f'graph TD\n a[{L()}] --> b({L()})\n',
 lambda:f'sequenceDiagram\n participant A as {L()}\n A->>B: {L()}\n Note over A,B: {L()}\n loop {L()}\n B-->>A: {L()}\n end\n',
 lambda:f'classDiagram\n class A["{q()}"] {{\n  {L()}\n  +f({L(3)}) {L(3)}\n }}\n A "{q()}" --> "{q()}" B : {L()}\n',
 lambda:f'stateDiagram-v2\n a : {L()}\n [*] --> a\n a --> b : {L()}\n state "{q()}" as c\n note right of a : {L()}\n',
 lambda:f'erDiagram\n A["{q()}"] {{\n  int x "{q()}"\n }}\n A ||--o{{ B : "{q()}"\n',
 lambda:f'gantt\n title {L()}\n section {L()}\n {L()} : a, 2024-01-01, 3d\n {L()} : after a, 2d\n',
 lambda:f'journey\n title {L()}\n section {L()}\n {L()}: 3: {L(3)}, {L(3)}\n',
 lambda:f'timeline\n title {L()}\n section {L()}\n {L()} : {L()} : {L()}\n',
 lambda:f'mindmap\n root(({L()}))\n  {L()}\n   a[{L()}]\n  b["{q()}"]\n',
 lambda:f'kanban\n a[{L()}]\n  b[{L()}]\n  c["{q()}"]@{{ assigned: "{q()}" }}\n',
 lambda:f'gitGraph\n commit id: "{q()}" tag: "{q()}"\n branch "{q()}"\n commit msg: "{q()}"\n',
 lambda:f'packet\n title {L()}\n 0-7: "{q()}"\n 8-15: "{q()}"\n',
 lambda:f'treeView-beta\n {L()}\n  "{q()}"\n   {L()}\n',
 lambda:f'xychart\n title "{q()}"\n x-axis "{q()}" ["{q()}", "{q()}"]\n y-axis "{q()}"\n bar "{q()}" [1, 2]\n line [2, 1]\n']
B=['graph TD','sequenceDiagram','classDiagram','stateDiagram','erDiagram','gantt','journey','timeline','mindmap','kanban','gitGraph','packet','treeView-beta','xychart']
def big():
    k=R.choice([3,20,62,63,64,65,66,130,900]); e=lambda f:''.join(f(i) for i in range(k)); w=R.randrange(16)
    return ['graph TD\n'+e(lambda i:f'subgraph s{i}\n')+'a\n'+'end\n'*k, 'graph LR\n'+e(lambda i:f'r-->n{i}\n'), 'graph TD\na'+'-->a'*k+'\n', 'graph TD\na["'+'('*k+')'*k+'"]\n',
     'sequenceDiagram\n'+R.choice(['loop','alt','rect'])+' x\n'+e(lambda i:'opt y\n')+'A->>B:m\n'+'end\n'*(k+1), 'sequenceDiagram\n'+'A->>+B:m\n'*k+'B-->>-A:n\n'*R.choice([k,k-1,k+1]),
     'classDiagram\n'+e(lambda i:f'namespace N{i} {{\n')+'class A\n'+'}\n'*k, 'classDiagram\nclass A{\n'+e(lambda i:f'+m{i}({"~List"*(i%5)})\n')+'}\n', 'classDiagram\n'+e(lambda i:f'A<|--B{i}\n'),
     'stateDiagram-v2\n'+e(lambda i:f'state s{i} {{\n')+'[*]-->a\n'+'}\n'*k, 'stateDiagram-v2\n'+e(lambda i:f's-->t{i}\n'), 'erDiagram\n'+e(lambda i:f'A||--o{{B{i}:h\n'),
     'mindmap\n'+e(lambda i:' '*i+f'n{i}\n'), 'treeView-beta\n'+e(lambda i:' '*i+f'n{i}\n'), '---\nconfig:\n'+e(lambda i:' '*(i+1)+f'k{i}:\n')+'---\ngraph TD\na-->b\n', 'graph TD\na@{ x: '+'['*k+']'*k+' }\n'][w]
def one():
    t=big() if R.random()<.05 else R.choice(F)()
    return t[:R.randint(0,len(t))] if R.random()<.15 else t
o=[one().replace('\0','') for _ in range(n)]
open(O+C+'hos.hex','w').write(''.join(t.encode().hex()+'\n' for t in o))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'hos.hex'],capture_output=True,text=True)
open(O+C+'hos.rust','w').write(r.stdout); print(r.returncode,len(o),r.stderr[-300:])
