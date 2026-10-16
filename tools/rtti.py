import struct,re,sys
EXE="/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
d=open(EXE,'rb').read()
secs=[(0x401000,0x1000,0x799f91),(0xb9b000,0x79b000,0x159837),(0xcf5000,0x8f5000,0x70000)]
def va(fo):
    for v,f,s in secs:
        if f<=fo<f+s:return v+fo-f
def fo(v):
    for sv,f,s in secs:
        if sv<=v<sv+s:return f+v-sv
rd=d[0x79b000:0x79b000+0x159837]; rdva=0xb9b000
dat=d[0x8f5000:0x8f5000+0x70000]
pat=re.compile(rb'\.\?AV[A-Za-z0-9_@?$]+@@\x00')
words=re.compile(sys.argv[1],re.I)
names={}
for blob,base in ((rd,rdva),(dat,0xcf5000)):
    for m in pat.finditer(blob):
        names[base+m.start()]=m.group().rstrip(b'\0').decode()
def find_dword(v,blob=rd,base=rdva):
    p=struct.pack('<I',v);i=0;out=[]
    while True:
        i=blob.find(p,i)
        if i<0:return out
        if i%4==0:out.append(base+i)
        i+=1
res=[]
for nva,n in names.items():
    if not words.search(n):continue
    td=nva-8
    for ref in find_dword(td):
        col=ref-12
        for vt in find_dword(col):
            res.append((n,hex(td),hex(col),hex(vt+4)))
for r in sorted(set(res)):print(*r)
print(len(names),'RTTI names;',len(set(res)),'vtables')
