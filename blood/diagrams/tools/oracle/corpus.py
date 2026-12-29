import re,sys,os,glob
R=glob.glob(os.path.expanduser('~/.cargo/registry/src/*/merman-ascii-0.8.0-alpha.5'))[0].rsplit('/',1)[0]
W=sys.argv[1]
HEAD=re.compile(r'^\s*(graph\b|flowchart|sequenceDiagram|classDiagram|stateDiagram|erDiagram|gantt\b|gitGraph|journey|kanban|mindmap|packet|timeline|treeView|xychart|pie\b|C4|block|quadrant|requirement|sankey|architecture|radar|treemap|swimlane|info\b|zenuml|venn|ishikawa|railroad|wardley|cynefin|event)',re.M)
raw=re.compile(r'\bb?r(#*)"(.*?)"\1',re.S)
norm=re.compile(r'"((?:[^"\\]|\\.)*)"',re.S)
def unesc(s):
    out=[];i=0
    while i<len(s):
        c=s[i]
        if c!='\\': out.append(c); i+=1; continue
        d=s[i+1]; i+=2
        if d=='n': out.append('\n')
        elif d=='t': out.append('\t')
        elif d=='r': out.append('\r')
        elif d=='0': out.append('\0')
        elif d=='u':
            j=s.index('}',i); out.append(chr(int(s[i+1:j].replace('_',''),16))); i=j+1
        elif d=='x': out.append(chr(int(s[i:i+2],16))); i+=2
        elif d=='\n':
            while i<len(s) and s[i] in ' \t\n\r': i+=1
        else: out.append(d)
    return ''.join(out)
def lits(t):
    i=0
    # one scanner, so a raw string is never read as a normal one
    tok=re.compile(r'//[^\n]*|\bb?r(#*)"|"|\'(?:\\.[^\']*|[^\\\'])\'')
    while True:
        m=tok.search(t,i)
        if not m: return
        if m[0].startswith('//') or m[0].startswith("'"): i=m.end(); continue
        if m[0]=='"':
            n=norm.match(t,m.start())
            if not n: return
            yield unesc(n[1]); i=n.end()
        else:
            e=t.find('"'+m[1],m.end())
            if e<0: return
            yield t[m.end():e]; i=e+1+len(m[1])
cases={}
def add(tag,s):
    if s.strip() and HEAD.search(s) and len(s)<200000: cases.setdefault(s,tag)
for root,tag in((R+'/merman-ascii-0.8.0-alpha.5','ascii'),(R+'/merman-core-0.8.0-alpha.5','core'),(R+'/merman-0.8.0-alpha.5','merman'),(W+'/crates','carrel')):
    for p in sorted(glob.glob(root+'/**/*.rs',recursive=True)):
        if 'generated' in p or W+'/target' in p: continue
        t=open(p,encoding='utf8').read()
        for s in lits(t):
            add(tag,s)
            for m in re.finditer(r'```mermaid\n(.*?)```',s,re.S): add(tag,m[1])
for p in sorted(glob.glob(R+'/merman-ascii-0.8.0-alpha.5/tests/testdata/**/*.*',recursive=True)):
    t=open(p,encoding='utf8').read()
    if p.endswith('.md'): continue
    add('ascii',t.split('\n---\n')[0]+'\n' if '\n---\n' in t else t)
for root in (W,R+'/merman-ascii-0.8.0-alpha.5',R+'/merman-core-0.8.0-alpha.5',R+'/merman-0.8.0-alpha.5'):
    for p in sorted(glob.glob(root+'/**/*.md',recursive=True)):
        if '/target/' in p: continue
        t=open(p,encoding='utf8').read()
        for m in re.finditer(r'^[ >]*```\s*mermaid[^\n]*\n(.*?)```',t,re.S|re.M): add('docs',m[1])
def kind(s):
    for l in re.sub(r'^\s*---.*?\n\s*---\s*\n','',s,count=1,flags=re.S).split('\n'):
        l=l.strip()
        if l and not l.startswith('%%'):
            return re.split(r'[^A-Za-z]',l)[0]or'?'
    return '?'
with open('cases/crates.hex','w') as f, open('cases/crates.tag','w') as g:
    for s,t in cases.items():
        f.write(s.encode('utf8','replace').hex()+'\n'); g.write(t+' '+kind(s)+'\n')
print(len(cases))
