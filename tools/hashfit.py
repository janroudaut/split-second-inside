import struct,zlib,itertools
from lz import lzss
from lzfit import d
M=0xffffffff
ents=[struct.unpack_from('<5I',d,0x18+20*k) for k in range(21)]
hs={e[4] for e in ents}
names=[n for n in lzss(d[0x1bc+4:0x1bc+270],1147).decode().split('\n') if n]
def mm2(b,seed=0):
    m=0x5bd1e995;n=len(b);h=(seed^n)&M;i=0
    while n-i>=4:
        k=int.from_bytes(b[i:i+4],'little');k=k*m&M;k^=k>>24;k=k*m&M;h=(h*m&M)^k;i+=4
    r=n-i
    if r>=3:h^=b[i+2]<<16
    if r>=2:h^=b[i+1]<<8
    if r>=1:h^=b[i];h=h*m&M
    h^=h>>13;h=h*m&M;h^=h>>15;return h
def crc_tab(poly):
    t=[]
    for i in range(256):
        c=i
        for _ in range(8):c=(c>>1)^poly if c&1 else c>>1
        t.append(c)
    return t
def crc(b,poly,init,xo,tab={}):
    t=tab.setdefault(poly,crc_tab(poly));c=init
    for x in b:c=t[(c^x)&0xff]^(c>>8)
    return c^xo
def mul(b,m,seed,add=0,xor=False):
    h=seed
    for c in b:h=((h^c)*m)&M if xor else (h*m+c+add)&M
    return h
def variants(s):
    for f in (lambda x:x,str.lower,str.upper):
        for g in (lambda x:x,lambda x:x.replace('/','\\')):
            for pre in ('','/','\\'):
                yield (f(g(pre+s))).encode()
hits=set()
for s in names:
  for b in variants(s):
    cands={'mm2':mm2(b)}
    for poly in (0xedb88320,0x82f63b78,0xeb31d82e):
      for init in (0,M):
        for xo in (0,M):cands[f'crc{poly:x}/{init:x}/{xo:x}']=crc(b,poly,init,xo)
    for m in (31,33,37,131,257,65599,0x01000193,0x1003f,0x9e3779b1):
      for seed in (0,5381,0x811c9dc5,1,0x1505):
        cands[f'mul{m}/{seed}']=mul(b,m,seed);cands[f'xmul{m}/{seed}']=mul(b,m,seed,xor=True)
    for k,v in cands.items():
      if v in hs:hits.add((k,s,b[:3]))
print(hits or 'none')
