import random,subprocess,sys,os
C='cases/'; O=os.environ['WORK']+'/'
n,seed=int(sys.argv[1]),int(sys.argv[2]); R=random.Random(seed)
T='b i br p span div svg math mi mo desc title foreignObject style script select template frameset noframes textarea input font img a a a table noscript annotation-xml iframe xmp plaintext custom-x td em SVG Style'.split()
A=['title','href','target','color','size','rel','style','class','onclick','data-x','aria-label','src','value','encoding','data-temp-href-target','TITLE','xlink:href','\ufefftitle','=x','x<','id']
V=['x','_blank',' y ','javascript:alert(1)','http://a.b','data:x','&lt;z','&#x20;q','text/html','漢','\ufeffm','a b','','&quot;k','red']
def attr():
    a=R.choice(A); r=R.random(); v=R.choice(V)
    if r<.15: return a
    if r<.3 and v and ' ' not in v: return a+'='+v
    return a+R.choice(['=','=',' = '])+(f"'{v}'" if r<.8 else f'"{v}"')
def tag():
    t=R.choice(T)
    if R.random()<.4: return f'</{t}>'
    return f'<{t}'+''.join(R.choice([' ',' ','/'])+attr() for _ in range(R.choice([0,0,1,1,2,4])))+R.choice(['>','>','>','/>',' />',' >'])
def L(): return ''.join(tag() if R.random()<.6 else R.choice(['x','two words','<','>','&amp;','<!--c-->','<![CDATA[q]]>','<![CDATA[a>b<i>','<![cdata[x]]>','</>','漢','%']) for _ in range(R.randint(1,9)))
def one():
    l=L()
    return R.choice([f'gantt\n title {l}\n a: 2024-01-01, 1d\n',f'gantt\n title {l}\n a: 2024-01-01, 1d\n',f'graph TD\n a["{l.replace(chr(34),chr(39))}"]\n',f'timeline\n {l.replace(":",";")}\n'])
o=[one() for _ in range(n)]
open(O+C+'gen.hex','w').write(''.join(t.encode().hex()+'\n' for t in o))
r=subprocess.run(['timeout','1500',O+'oracle.sh','art',O+C+'gen.hex'],capture_output=True,text=True)
open(O+C+'gen.rust','w').write(r.stdout); print(r.returncode,len(o),r.stderr[-300:])
