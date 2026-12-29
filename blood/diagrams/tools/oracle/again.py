# again.py: runs Rust 60 times on the differing cases: does its own answer change, and is ours one of them?
import subprocess,collections
import os; C='cases/'; D='blood-dump'
bad=open(C+'bad.hex').read().split(); b=open(C+'bad.blood').read().split('\n')
seen=[set() for _ in bad]
for _ in range(60):
    for s,x in zip(seen,subprocess.run(['target/release/mermaid-oracle','art',C+'bad.hex'],capture_output=True,text=True).stdout.split('\n')): s.add(x)
print(collections.Counter(('varies' if len(s)>1 else 'steady','ours among them' if y in s else 'ours not') for s,y in zip(seen,b)))
for i,(s,y) in enumerate(zip(seen,b)):
    if len(s)==1: print('steady',i)
