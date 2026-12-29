import sys,random,subprocess,os
C=os.environ.get('CASES','cases/'); O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
p=lambda x: R.random()<x
W=['jan','Feb','Q1 2024','漢字','"two words"','"漢 b"','"e\u0301x"','a+b','"`md`"','""','"  "','12','"a,b"','"[x]"','long-name-here','"<b>b</b>"','"a#35;b"','é','ß','x_1','"a;b"','"a\nb"','👍','"👍"','²']
def num():
    return R.choice([lambda:str(R.randint(0,10)),lambda:str(R.randint(-50,500)),lambda:'%.2f'%R.uniform(-5,20),lambda:R.choice(['.5','+3','0.25','0.35','0.05','-.05','2.50','1000000','123456789012345678901234567890','0.0000000001','1.95','99.95','-0.04','9'*400,'0.75','1.25'])])()
def one():
    odd=R.choice([0,0,.05,.25]); out=[R.choice(['xychart-beta']*4+['xychart','xychart-beta horizontal','xychart horizontal','XYChart','xychart vertical']) if p(1-odd) else R.choice(['xychart x','xychart-betax','xychart HORIZONTAL','xychart-beta %% c','xychart; line [1]'])]
    pos=p(.6); 
    def nm():
        if pos and p(.9): return str(R.randint(0,100))
        return num()
    def lst(f,k): return '['+R.choice([', ',',',' , ']).join(f() for _ in range(k))+']'
    k=R.choice([1,2,3,4,5,8,12])
    def rng(): return nm()+R.choice([' --> ','-->'])+nm()
    b=[]
    if p(.4): b.append('title '+R.choice(W))
    if p(.6):
        t=R.choice(['','',R.choice(W)+' ']); b.append('x-axis '+t+R.choice([lst(lambda:R.choice(W),max(1,k+R.choice([0,0,0,-1,1,2]))),lst(lambda:R.choice(W[:3]),k),rng(),'' if t else rng()]))
    if p(.6):
        t=R.choice(['','',R.choice(W)+' ']); b.append('y-axis '+t+R.choice([rng(),rng(),'' if t else rng()]))
    for _ in range(R.choice([1,1,1,2,3])):
        def pt(): return nm()+(' '+R.choice(['"a"','"b c"','""','"漢"']) if p(.08) else '')
        b.append(R.choice(['bar ','line '])+(R.choice(W)+' ' if p(.3) else '')+lst(pt,max(1,k+R.choice([0,0,0,0,1,-1]))))
    if p(.1): b.append(R.choice(['accTitle: t','accDescr: d','accDescr {\n a "\n b" }','accDescr { a ; b } line [1]','accDescr { x','%% c','title a b; bar [1,2]']))
    if p(.15): R.shuffle(b)
    if p(odd): b.insert(R.randint(0,len(b)),R.choice(['x-axis','y-axis [a]','line [a]','line [1,,2]','line []','bar [1,2','bar [1] x','bar [1 "a" b]','nope','title "a" b','title a!b','x-axis a b --> 5','x-axis [a, b] c','x-axis a 1 --> 2 --> 3','y-axis a --> b','x-axis -- 1 --> 2','title a -->b','title a--> b','linear [1,2]','barx y [3]','x-axis a1 --> 5','x-axis a 1-->5','bar [1.]','bar [1e5]','bar [--1]','accTitle x','accDescr {a} b','y-axis 10 --> 0','x-axis "a" "b"','title "a','title a[1','bar[1,2]','line"t"[1,2]']))
    t='\n'.join([out[0]]+['  '+s for s in b])+('\n' if p(.8) else '')
    if p(.3):
        c=['showTitle','showDataLabel','showDataLabelOutsideBar']; ax=['showLabel','showTitle','showTick','showAxisLine']
        y='---\nconfig:\n  xyChart:\n'
        if p(.2): y+='    chartOrientation: horizontal\n'
        if p(.7): y+='    showDataLabel: true\n'
        if p(.4): y+='    showDataLabelOutsideBar: true\n'
        if p(.1): y+='    showTitle: false\n'
        for a in ['xAxis','yAxis']:
            if p(.4): y+=f'    {a}:\n'+''.join(f'      {q}: {R.choice(["false","true"])}\n' for q in R.sample(ax,R.randint(1,4)))
        t=y+'---\n'+t
    return t
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
