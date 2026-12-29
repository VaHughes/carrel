import random,sys
r=random.Random(7); out=[]
def h(b): return b.hex()
def add(b,split=False):
    out.append(h(b))
    if split:
        for i in range(1,len(b)): out.append(h(b[:i])+','+h(b[i:]))
        out.append(','.join(h(bytes([x])) for x in b)); out.append(h(b)+'+')
        out.append(','.join(h(bytes([x]))+'+' for x in b))
E=b'\x1b'
for a in range(256):
    add(bytes([a]),True); add(bytes([a])+b'x'); add(E+bytes([a]),True); add(E+b'['+bytes([a]),True); add(E+b'O'+bytes([a]),True); add(E+b'[['+bytes([a]),True)
    for b in range(256):
        add(bytes([a,b])); add(E+bytes([a,b])); add(E+b'['+bytes([a,b]))
for d in range(300):
    for tail in (b'~',b'u'):
        for m in ('','1','2','5','9','17','33','65','129','255','256','0','2:1','2:2','2:3','2:4','2:x','+3','-1',':','3:'):
            add(E+b'['+str(d).encode()+(b';'+m.encode() if m else b'')+tail)
for f in b'ABCDEFGHPQRSZIOMcnx@':
    for m in list(range(258))+['','+','1:2','6:3','x','2;3','2x','é']:
        add(E+b'[1;'+str(m).encode()+bytes([f])); 
        if isinstance(m,str) or m<20: add(E+b'['+str(m).encode()+bytes([f]))
for cb in range(300):
    for t in b'Mm':
        for x,y in (('1','1'),('80','24'),('0','5'),('5','0'),('65535','65536'),('+3','004'),('','2')):
            add(b'%c[<%d;%s;%s%c'%(27,cb,x.encode(),y.encode(),t))
        add(b'\x1b[<%d;3;4;%c'%(cb,t)); add(b'\x1b[%d;3;4%c'%(cb,t)); add(b'\x1b[%d;0;70000%c'%(cb,t)); add(b'\x1b[%d;3%c'%(cb,t))
    if cb<256:
        for x in (0,31,32,33,34,127,128,200,255): add(b'\x1b[M'+bytes([cb,x,255-x]),x==33)
for cp in list(range(57340,57470))+[0,9,10,13,27,32,65,97,127,128,0xd7ff,0xd800,0xdfff,0xe000,0x10ffff,0x110000,4294967295,4294967296]:
    for m in ['']+list(range(0,130,1))+[255,'2:3','1:2']:
        s=';%s'%m if m!='' else ''
        add(b'\x1b[%s%su'%(str(cp).encode(),s.encode()))
    for sh in ('65','','x','55296','1114112','65:66'):
        for m in (1,2,4,6,10): add(f'\x1b[{cp}:{sh};{m}u'.encode())
        add(f'\x1b[{cp}:{sh}u'.encode())
for s in (b'?1u',b'?u',b'?31u',b'?64;1c',b'?c',b'?62;c',b'12;40R',b'R',b'1R',b'I',b'O'): add(E+b'['+s+b'q',True)
pastes=['','a','héllo\nworld','\x1b[201','日本🇯🇵','x'*3000,'\x1b[A','q\x1b[200~r']
for p in pastes: add(b'\x1b[200~'+p.encode()+b'\x1b[201~z',len(p)<100)
for _ in range(3000):
    p=bytes(r.choice([r.randrange(256),0x80,0xc3,0xe2,0xf0,0x9f,0x41]) for _ in range(r.randrange(12)))
    add(b'\x1b[200~'+p+b'\x1b[201~z')
texts=['é','日','🎉','👨‍👩‍👧','Ā','ß','Σ']
for t in texts: add(t.encode(),True); add(E+t.encode(),True); add(t.encode()[:-1]+b'q',True)
frag=[b'\x1b',b'[',b'O',b'<',b';',b':',b'M',b'm',b'~',b'u',b'A',b'R',b'P',b'?',b'1',b'2',b'3',b'0',b'57441',b'\xc3',b'\xa9',b'\xf0\x9f',b'\x8e\x89',b'q',b'\r',b'\n',b'\t',b'\x7f',b'\x00',b'200~',b'\x1b[200~',b'\x1b[201~',b'\x1b[<0;3;4M',b'\x1b[',b'\x1b[1;5C',b'\x80',b'\xff',b'+',b'-',b' ']
for _ in range(300000):
    b=b''.join(r.choice(frag) for _ in range(r.randrange(1,11)))
    parts=[];i=0
    while i<len(b):
        j=min(len(b),i+r.randrange(1,8)) if r.random()<.5 else len(b); parts.append(h(b[i:j])+('+' if r.random()<.15 else '')); i=j
    out.append(','.join(parts))
for _ in range(150000):
    s='\x1b['+r.choice(['','<','?','','','M'])+';'.join(r.choice(['','1','2','5','32','35','64','65','255','256','200','201','27','97','97:65','2:3','1:1','2:','+7','65535','65536','99999999999999999999','é']) for _ in range(r.randrange(5)))+r.choice('ABCDFHMmRPQSuuuu~~~~cZ@ x')
    b=s.encode(); k=r.randrange(len(b)+1); out.append(h(b) if r.random()<.6 or k in(0,len(b)) else h(b[:k])+','+h(b[k:]))
open(sys.argv[1],'w').write('\n'.join(out)+'\n'); print(len(out))
