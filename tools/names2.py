import os,re,glob,json
M=0xffffffff
unn=set(int(os.path.basename(p)[:8],16) for p in glob.glob('out/*/_unnamed/*.bin'))
res={int(k,16):v for k,v in json.load(open('tools/names.json')).items()}
def hs(s,x=0):
    for c in s:x=(x*31+c)&M
    return x
pat=re.compile(rb'[A-Za-z0-9_.\-]{3,80}\.[A-Za-z0-9]{2,8}')
bases=set()
for p in glob.glob('out/**/*',recursive=True)+['/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe']:
    if os.path.isfile(p) and os.path.getsize(p)<40_000_000:
        for m in pat.findall(open(p,'rb').read()):bases.add(m.lower())
bases={b for b in bases if b.count(b'.')==1 or True}
print('bases',len(bases))
for rnd in range(3):
    dirs={v.rsplit('/',1)[0].encode()+b'/' for v in res.values() if '/' in v}
    # prefixes: all parent dirs too
    for d in list(dirs):
        parts=d.rstrip(b'/').split(b'/')
        for i in range(1,len(parts)):dirs.add(b'/'.join(parts[:i])+b'/')
    dirs.add(b'')
    new=0
    pre={d:hs(d) for d in dirs}
    for d,hd in pre.items():
        for b in bases:
            x=hd
            for c in b:x=(x*31+c)&M
            if x in unn and x not in res:res[x]=(d+b).decode('latin1');new+=1
    print('round',rnd,'dirs',len(dirs),'new',new,'total',len(res))
    if not new:break
json.dump({'%08x'%k:v for k,v in res.items()},open('tools/names.json','w'),indent=0)
