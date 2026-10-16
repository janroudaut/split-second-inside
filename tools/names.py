import os,re,sys,collections,glob
M=0xffffffff
def h(s):
    x=0
    for c in s.encode('latin1'):x=(x*31+c)&M
    return x
unn={}
for p in glob.glob('out/*/_unnamed/*.bin'):
    unn.setdefault(int(os.path.basename(p)[:8],16),[]).append(p)
print('unnamed hashes',len(unn),'files',sum(map(len,unn.values())))
# types
mag=collections.Counter()
for ps in unn.values():
    with open(ps[0],'rb') as f:b=f.read(16)
    t='xml' if b[:5]==b'<?xml' or b[:1]==b'<' else 'txt' if all(32<=c<127 or c in(9,10,13) for c in b) else b[:4].hex()
    mag[t]+=1
print(mag.most_common(15))
# dictionary of strings
pat=re.compile(rb'[A-Za-z0-9_./\\\- ]{4,200}')
cands=set()
srcs=glob.glob('out/**/*',recursive=True)+['/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe']
for p in srcs:
    if not os.path.isfile(p):continue
    if os.path.getsize(p)>40_000_000:continue
    for m in pat.findall(open(p,'rb').read()):
        s=m.decode('latin1').strip()
        cands.add(s)
        if '\\' in s:cands.add(s.replace('\\','/'))
print('cands',len(cands))
hit={}
for s in cands:
    for v in {s,s.lower(),s.lstrip('/')}:
        x=h(v)
        if x in unn:hit[x]=v
print('resolved',len(hit),'of',len(unn))
for x,v in list(hit.items())[:25]:print('%08x'%x,v)
import json;json.dump({'%08x'%k:v for k,v in hit.items()},open('tools/names.json','w'),indent=0)
