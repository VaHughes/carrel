import re,random,glob,subprocess,sys,collections
random.seed(748)
P='../../../../crates/carrel-core/src/hyphen/hyph-'
F=dict(en='en-us',de='de-1996',fr='fr',es='es',it='it',pt='pt',nl='nl',da='da',nb='nb',pl='pl')
import gettext
LOC=dict(en=['en_GB','en_US','en_CA'],de=['de'],fr=['fr'],es=['es'],it=['it'],pt=['pt','pt_BR'],nl=['nl'],da=['da'],nb=['nb','nn','no'],pl=['pl'])
def data(f):
    try: s=open(f,encoding='utf-8').read()
    except FileNotFoundError: return []
    return [x.strip() for x in s.split('\n') if x.strip() and not x.strip().startswith('%')]
out=open('words.tsv','w',encoding='utf-8'); stats={}
kinds=open('kinds.txt','w')
PRE=['(','«\u00a0','“','‘','"','„','¿','[','\u202f','\'']
SUF=['.',',',').','”',"'s",'’s','’',"'",'…','!?','\u00a0»','-','x9','\u00ad','(','’t','’s.',"'S"]
for l,f in F.items():
    words=collections.OrderedDict()
    st={}
    def add(k,w):
        if '\n' in w or '\t' in w or '\r' in w or w in words: return
        words[w]=k; st[k]=st.get(k,0)+1
    pats=[re.sub('[0-9]','',x) for x in data(P+f+'.pat.txt')]
    for p in pats:
        add('pattern',p); add('pattern',p.strip('.'))
    for x in data(P+f+'.hyp.txt'):
        for w in x.split(): add('exception',w); add('exception',w.replace('-',''))
    real=set()
    for loc in LOC[l]:
        for m in glob.glob(f'/usr/share/locale/{loc}/LC_MESSAGES/*.mo'):
            try: cat=gettext.GNUTranslations(open(m,'rb'))._catalog
            except Exception: continue
            for k,v in cat.items():
                for t in ([v]+([k if isinstance(k,str) else k[0]] if l=='en' else [])): real.update(t.split())
    if l=='en':
        for t in open('/usr/share/dict/cracklib-small',encoding='utf-8',errors='ignore'): real.add(t.strip())
    real=sorted(real); random.shuffle(real)
    for w in real[:150000]: add('real',w); add('real',re.sub(r'^\W+|\W+$','',w).lower())
    alpha=sorted(set(''.join(pats))-{'.','-'})
    frag=[p.strip('.') for p in pats if p.strip('.')]
    for _ in range(60000):
        w=''.join(random.choice(frag) for _ in range(random.randint(1,14)))
        add('generated',w)
    for _ in range(20000):
        w=''.join(random.choice(alpha) for _ in range(random.randint(1,70))); add('generated',w)
    for n in range(1,75):
        for a in alpha: add('generated',a*n)
    base=[w for w in list(words) if 4<=len(w)<=40]
    for _ in range(40000):
        w=random.choice(base); r=random.random()
        if r<.3: w=random.choice(PRE)+w+random.choice(SUF)
        elif r<.5: w=w+random.choice(SUF)
        elif r<.6: w=w[0].upper()+w[1:]
        elif r<.7: i=random.randrange(len(w)); w=w[:i]+w[i].upper()+w[i+1:]
        elif r<.8: i=random.randrange(len(w)); w=w[:i]+random.choice("'’İßẞåÅΩ日ĳǆ_-.7\u00ad\U0001F600\u0301")+w[i:]
        elif r<.9: w=random.choice(PRE)*random.randint(1,3)+w
        else: w=random.choice(base)+random.choice(["'",'’'])+w
        add('decorated',w)
    for w in words: out.write(f'{l}\t{w}\n')
    for k in words.values(): kinds.write(k+'\n')
    print(l,len(words),st, 'non-ascii',sum(not w.isascii() for w in words))
