import sys,random,subprocess,os
C=os.environ.get('CASES','cases/'); O=os.environ['WORK']+'/'
R=random.Random(int(sys.argv[2])); n=int(sys.argv[1])
p=lambda x: R.random()<x
F=['YYYY-MM-DD']*8+['YYYY-MM-DD HH:mm','DD/MM/YYYY','X','x','HH:mm','YYYY-MM-DDTHH:mm:ss.SSSZ','D-M-YY','Do MMMM YYYY','MMM D, YYYY'.replace(',',''),'h:mm A','hh:mm:ss a','dddd D MMM','[week] D','YYYYMMDD','DMYYYY','DM','H:m:s','SS S','MM','DD','YYYY','YYYY-MM-DD ZZ','ddd','[monday]','M/D','Dh','sS']
NOEX=True
def date(): return (R.choice([2023,2024,2025] if not NOEX else [1,1969,1970,2019,2020,2023,2024,2024,2024,2100]+([9999] if NOEX else [])),R.choice([1,2,2,3,6,9,10,11,12]),R.choice([1,2,5,9,10,11,12,13,21,22,23,28,29,30,31]),R.randint(0,23),R.randint(0,59),R.randint(0,59),R.randint(0,999))
Mn=['January','February','March','April','May','June','July','August','September','October','November','December']
Dn=['Monday','Tuesday','Wednesday','Thursday','Friday','Saturday','Sunday']
def wr(f,d):
    y,mo,da,h,mi,s,ms=d; h12=h%12 or 12
    T=[('YYYY','%04d'%y),('MMMM',Mn[mo-1]),('MMM',Mn[mo-1][:3]),('MM','%02d'%mo),('M',str(mo)),('Do',str(da)+R.choice(['th','st','nd'])),('DD','%02d'%da),('D',str(da)),('HH','%02d'%h),('H',str(h)),('hh','%02d'%h12),('h',str(h12)),('mm','%02d'%mi),('m',str(mi)),('ss','%02d'%s),('s',str(s)),('SSS','%03d'%ms),('SS','%02d'%(ms//10)),('S',str(ms//100)),('ZZ',R.choice(['+0200','-0530','Z'])),('Z',R.choice(['+02:00','-05:30','Z'])),('A',R.choice(['AM','PM'])),('a',R.choice(['am','pm'])),('x',str(1700000000000+h*3600000)),('X',str(1700000000+h*3600)),('dddd',R.choice(Dn)),('ddd',R.choice(Dn)[:3]),('YY','%02d'%(y%100))]
    o='';i=0
    while i<len(f):
        if f[i]=='[' and ']' in f[i:]: j=f.index(']',i); o+=f[i+1:j]; i=j+1; continue
        for k,v in T:
            if f.startswith(k,i): o+=v; i+=len(k); break
        else: o+=f[i]; i+=1
    return o
def cs(s): return R.choice([s,s,s.lower(),s.upper()])
def loose():
    y,mo,da,h,mi,s,ms=date()
    return R.choice([f'{y:04}-{mo:02}-{da:02}',f'{y}-{mo}-{da}',f'{y:04}/{mo}/{da}',f'{y:04}-{mo:02}-{da:02}T{h:02}:{mi:02}:{s:02}.{ms}Z',f'{y:04}-{mo:02}-{da:02} {h}:{mi:02}',f'{y:04}-{mo:02}-{da:02}t{h}:{mi:02}:{s:02} +05:30',f'{y:04}/{mo}/{da} {h}:{mi}:{s}.{ms:03}999-0230',f'{mo}-{da}-{y%100:02}-{h}:{mi:02}',f'{mo}-{da}-{y}-{h}:{mi:02}:{s:02}.{ms}x',f'{y}',f'{y%100}','12000',f'+00{y:04}-{mo:02}-{da:02}',f'-00{y:04}-{mo:02}-{da:02}','tomorrow','2024-13-01','-000000-01-01','2024-1-1 5:3漢','99999999999','1-2-3-4:5'])
def dur(): return R.choice(['1','2','3','5','10','0','30','1.5','0.25','7','1.',*(['999999999999'] if NOEX else []),'.5'])+R.choice(['d','d','d','h','m','w','s','ms','M','y','q',''])
def one():
    global NOEX
    NOEX=p(.6)
    odd=R.choice([0,0,.04,.2]); f=R.choice(F) if p(.6) else 'YYYY-MM-DD'
    if p(odd): f=''.join(R.choice(['YYYY','MM','D','M','H','h','a',' ','-',':','漢','[x]','[','m','s','Do','ddd']) for _ in range(R.randint(1,5)))
    out=['gantt' if p(.95) else R.choice(['GANTT','gantt title x','gantt a: 5d','ganttx: 1d','gantt %% c'])]
    fl=''
    if p(.85): out.append('dateFormat '+f+R.choice(['']*6+[' ','#x',';']))
    else: f='YYYY-MM-DD'; 
    if p(.3): out.append(R.choice(['title Plan 漢 x','title  two','axisFormat %m/%d','tickInterval 1week','todayMarker off','inclusiveEndDates','topAxis','accTitle: t','accDescr: d','accDescr {\n a\n b }','weekend friday','weekday monday','weekend Saturday']))
    if not NOEX:
        for _ in range(R.randint(1,2)):
            k=[]
            for _ in range(R.randint(1,3)): k.append(R.choice(['weekends','weekends','monday','Sunday','friday','tuesday wednesday']+[wr(f,(2024,R.randint(1,3),R.randint(1,28),0,0,0,0)).replace(' ','')]*2+[f'2024-0{R.randint(1,3)}-{R.randint(1,29):02}']*3))
            out.append(R.choice(['excludes ']*4+['includes '])+R.choice([', ',' ',',']).join(k))
    ids=[]
    base=R.choice([None,2024])
    for i in range(R.randint(0,8)):
        if p(.2): out.append('section '+R.choice(['A','B','漢字 part','a b','']))
        tg=[R.choice(['active','done','crit','milestone','vert',' crit ']) for _ in range(R.choice([0,0,0,1,2]))]
        def d():
            x=date()
            if base: x=(2024,R.randint(1,3))+x[2:]
            return wr(f,x) if p(.75) else (cs(wr(f,x)) if p(.4) else loose()) if p(.5) else wr(f,x)
        st=R.choice([None,d(),d(),'after '+' '.join(R.choice(ids or ['z']) for _ in range(R.randint(1,3))),R.choice(['after ','after  漢','after\t漢','afterx','after \t漢','after zz','after __proto__'])])
        en=R.choice([dur(),dur(),dur(),d(),d(),'until '+' '.join(R.choice(ids+[f't{i+1}']) for _ in range(R.randint(1,2)))])
        a=list(tg)
        if p(.5) and st is not None:
            k=f't{i}' if p(.95) else R.choice(['a b','__proto__','t0','']); ids.append(k); a.append(k)
        if st is not None: a.append(st)
        a.append(en)
        s=R.choice(['Task','Long name of a task that is really very much too long for one line of the drawing, so','漢字','a b  ','x'])+f'{i}'+R.choice([' :',':',': '])+R.choice([', ',',']).join(a)
        if p(odd): s=R.choice([s+' ; x',s+' %% c',s+', x, y, z',': x','nocolon','a:','a: ,','%% c','click t0 href "http://a.b"','click t0,t1 call f(a, b)','click t0 f','click t0','click t0 href "a" call g() "t"','click t0 href x','click a b c','section','title','excludes','weekend monday','weekday x','accDescr {','accTitle x','click t0 call f(','dateFormat #','accDescr{a}\n','accDescr {a} b: 5d'])
        out.append(('  ' if p(.7) else '')+s)
    t='\n'.join(out)+('\n' if p(.8) else '')
    if p(.03): t='---\ntitle: "T"\n---\n'+t
    return t
out=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in out))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,r.stderr[-300:])
