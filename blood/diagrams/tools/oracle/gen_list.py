"""gen_list.py COUNT SEED, with KIND= one of the list-shaped diagrams."""
import sys,random,subprocess,os
C=os.environ.get('CASES','cases/'); K=os.environ['KIND']
O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
W=['has','a long description here that goes on and on','漢字を書く','e\u0301x','👨‍👩‍👧 fam','one<br/>two','x\\ny','<b>b</b>','#35;1','a &lt; b','','places  two','tail ','\ttab','<script>x</script>ok','a;b','a#b','a:b','a: b','"q"',"it's",'50%','%%c','x'*90,'漢'*45,'ﬁ\u00a0nb','&amp;','{x}','Unicode 名前 with several words to wrap over the line end now']
w=lambda: R.choice(W if R.random()<.5 else W[:6])
ws=lambda: ' '.join(w() for _ in range(R.choice([1,1,1,2,3,6])))
ODD=[1.0]
p=lambda x: R.random()<(x if x>.5 else x*ODD[0])
def common(ci=False):
    r=R.random()
    if r<.3: return 'title '+R.choice(['','  '])+ws()
    if r<.35: return R.choice(['title','titlex','title:','TITLE up','title\t t'])
    if r<.55: return 'accTitle'+R.choice([':',': ',' : ',''])+ws()
    if r<.75: return 'accDescr'+R.choice([':',': ',' : '])+ws()
    b='accDescr'+R.choice([' {','{','\n{','  { '])+R.choice(['','one line','\n  two\n\n   lines  x\n','\n%% c\n a # b ; c\n'])+R.choice(['}','}','}','}',' } more: 3','}: x','}\n','']if p(.4) else ['}'])
    return b
def journey():
    out=[R.choice(['journey']*12+['journey x','journey %% c','journey ;','journey # c','Journey'])]
    for _ in range(R.randint(0,10)):
        r=R.random()
        if r<.2: out.append(common())
        elif r<.4: out.append(R.choice(['section ','section  ','Section ','section'])+R.choice(['A','B',ws(),'A: b','']))
        elif r<.45: out.append(R.choice(['%% c','# x','','; x','%%{init: {}}%%']))
        else:
            sc=R.choice(['1','5','3.7','-2','1e3','abc','','NaN','inf','1e30','-1e30','+4','.5','5.',' 7 ','0x1','1_0','漢'])if p(.4) else str(R.randint(0,7))
            pe=R.choice([': '+', '.join(R.choice(['Me','Cat','漢','','a b']) for _ in range(R.randint(1,4))),'',':',': a: b',': a,,b,'])
            out.append(ws()+(': '+sc+pe if p(.95) else R.choice(['',':',': '])))
    return out
def timeline():
    out=[R.choice(['timeline']*10+['timeline LR','timeline TD','timeline td %% x','timeline # c','timeline#c','timeline LR#c','timeline LR x','timeline  %%','Timeline','timelineLR'])]
    for _ in range(R.randint(0,10)):
        r=R.random()
        if r<.2: out.append(common())
        elif r<.35: out.append(R.choice(['section ','section  ','Section ','section'])+R.choice(['A','B',ws(),'A: b','']))
        elif r<.42: out.append(R.choice(['%% c','# x','',';x','%%{init: {}}%%']))
        elif r<.6: out.append(R.choice([': ',':  '])+ws())
        else: out.append(R.choice(['2002','2004',ws()])+''.join(R.choice([' : ',': ',' :  ',' :' if p(.1) else ' : '])+w() for _ in range(R.randint(0,3))))
    return out
def packet():
    out=[R.choice(['packet-beta']*5+['packet']*5+['packet-beta 0-3: "a"','packet 0: "x"','packet %% c','packet-betax','packetx','packet title T'])]
    at=0
    qs=lambda: R.choice(['"%s"'%ws().replace('"','\\"'),"'%s'"%ws().replace("'",''),'"a\\nb"','"%% in"','""']) if p(.4) else '"%s"'%R.choice(W[:4])
    for _ in range(R.randint(0,14)):
        r=R.random()
        if r<.12: out.append(common()); continue
        if r<.17: out.append(R.choice(['','%% c','  '])); continue
        k=R.choice([1,2,4,8,16,16,31,32,33,64,100]); f=R.random()
        g=R.choice(['','',' ']) 
        if f<.5: s=f'{at}{g}-{g}{at+k-1}'; at+=k
        elif f<.65: s=f'{at}'; at+=1
        elif f<.93: s=f'+{g}{k}'; at+=k
        else: s=R.choice(['0-1','07','+0',f'{at}-{at-1}','5','99999999999999999999','+9223372036854775807',f'{at}-9223372036854775807','-','+','x'])
        out.append(s+R.choice([':',': ',' : ','::' if p(.1) else ': '])+qs()+(R.choice([' ','%% c',' %% "',' x','"'])if p(.15) else ''))
    if p(.2): out.insert(0,'---\nconfig:\n  packet:\n    bitsPerRow: '+R.choice(['8','16','1','0','-3','"8"','8.5','64','null','9223372036854775807'])+'\n---')
    return out
def tree():
    out=[R.choice(['treeView-beta']*14+['treeView-beta x','treeView-beta %% c','treeView-beta:'])]
    for _ in range(R.choice([0,0,0,1,2])): out.append(common())
    box=p(.35); st=R.choice([4,4,2,3,5]); ind=0
    def name():
        s=R.choice(['src/','a.rs','README.md','"quo ted"',"'q'",'漢字','a b c','icon','x: y','a:::','/','//',ws()]) if p(.5) else R.choice(['src/','lib/','main.rs'])
        if p(.25): s+=R.choice([' ',' ','  ','\t',''])+R.choice(['## note 漢 %% x','##','icon(folder)','icon()','icon(a:b)','icon(:b)','icon(a:)','icon(a b)','icon(','icon(a:b:c)',':::cls',':::  cls',':::9','::: big icon(x) ## d',':::a :::b','extra'])
        return s
    for _ in range(R.randint(0,14)):
        ind=max(0,ind+R.choice([1,1,0,0,-1,-2])) if p(.9) else R.randint(0,40)
        if box:
            r=R.random()
            if r<.08: out.append(R.choice(['│','│   │','','  ','└──','├── ','───','root/','  x','a └── b','%% c']))
            else: out.append((R.choice(['│','┃',' '])+' '*(st-1))*ind+R.choice(['├','└','┣','┗'])+R.choice(['── ','━━ ','─','─\t','']) + name())
        else:
            if p(.05): out.append(common())
            out.append(R.choice([' '*st*ind,' '*st*ind,'\t'*ind,' '*R.randint(0,9)])+name())
    return out
NB=[('[',']'),('(',')'),('((','))'),(')','('),('))','(('),('{{','}}'),('(-','-)'),('-)','(-')]
def nodeish(mm):
    i=R.choice(['a','id1','docs','todo','','漢','a b','x '])
    t=ws().replace('"','').replace('%%','') if ODD[0]<.5 and R.random()<.9 else R.choice([ws(),ws().replace('"',''),'"`md **b**`"','"%s"'%w().replace('"',''),'`tick`','"a ] b"','','"open','"` open','two\nlines' if mm else 'two','x %% y','"x %% y"'])
    r=R.random()
    if r<.3: return ws() if ODD[0]>.5 else R.choice(W[:6])
    if ODD[0]<.5: i=R.choice(['a','docs','漢'])
    a,b=R.choice(NB if R.random()<.5 else NB[:3])
    s=(i if p(.75) else '')+a+t+b
    if p(.06): s+=R.choice([' x',' %% c',']','  '])
    if p(.04): s=s[:R.randint(0,len(s))]
    return s
def mindmap():
    out=[R.choice(['mindmap']*12+['mindmap root','mindmap  %% c','mindmapx','Mindmap'])]
    if p(.93): out.append('  '+R.choice(['root','root((mindmap))','root[Root 漢]','((r))',nodeish(1)]))
    ind=2
    for _ in range(R.randint(0,16)):
        ind=max(R.choice([2,2,2,3,1]),ind+R.choice([1,1,0,0,-1,-2])) if p(.95) else R.randint(0,70)
        r=R.random()
        out.append(('\t'*ind if p(.05) else '  '*ind)+(R.choice(['::icon(fa fa-x)','::icon( )','::icon(','::ICON(a) b',':::cls a',':::','::: big','%% c','']) if r<.12 else nodeish(1)))
    if p(.05): out.insert(0,'---\nconfig:\n  look: handDrawn\n  theme: redux\n---')
    return out
def kanban():
    out=[R.choice(['kanban']*12+['kanban a','kanban  %% c','kanbanx','Kanban'])]
    base=R.choice([2,2,2,0,4])
    M=["ticket: MC-1","priority: 'High'",'priority: "Very High"','assigned: knsv','icon: x','label: "new <b>l</b>"','label: 5','ticket: 12','ticket: 1.50','ticket: null','assigned: true','ticket: [a, "b c"]','ticket: {a: 1}','shape: rect','shape: Rect','shape: a_b','foo: bar','label: ""','assigned: "two\n   lines"','ticket: 漢','ticket:']
    for _ in range(R.randint(0,14)):
        r=R.random(); d=base if r<.3 else base+2 if r<.93 else R.randint(0,7)
        s=R.choice([nodeish(0),R.choice(['todo[Todo]','done[Done]','id1[x]','docs[Docs]','a[A]'])])
        if p(.3): s+=R.choice(['@{ ','@{',' @{\n   '])+R.choice([', ',',\n  ','\n  ']if p(.2) else [', ']).join(R.choice(M) for _ in range(R.randint(0,3)))+R.choice([' }','}','\n}','} x','' ] if p(.2) else [' }'])
        if p(.08): s=R.choice(['::icon(a)','::icon()',':::cls','%% c','','::icon(a) x','@{ ticket: 1 }'])
        out.append(' '*d+s)
    return out
def one():
    ODD[0]=R.choice([1,.3,.1,0])
    o={'journey':journey,'timeline':timeline,'packet':packet,'treeView-beta':tree,'mindmap':mindmap,'kanban':kanban}[K]()
    o=[('  '+x if K in('journey','timeline','packet') and i and p(.7) else x) for i,x in enumerate(o)]
    return '\n'.join(o)+('\n' if p(.8) else '')
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
