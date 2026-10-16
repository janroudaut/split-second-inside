import struct,itertools
from lzfit import entry
us,src=entry(0x51e6,125)
def dec(lb,lmin,dmin,lowlen,be,absd):
    out=bytearray();i=0
    while i<len(src) and len(out)<us:
        f=src[i];i+=1
        for b in range(8):
            if len(out)>=us:break
            if f>>b&1:
                if i>=len(src):return None
                out.append(src[i]);i+=1
            else:
                if i+1>=len(src):return None
                t=int.from_bytes(src[i:i+2],'big' if be else 'little');i+=2
                if lowlen:l=(t&((1<<lb)-1))+lmin;x=(t>>lb)+dmin
                else:x=(t&((1<<(16-lb))-1))+dmin;l=(t>>(16-lb))+lmin
                dist=len(out)-x if absd else x
                if dist<=0 or dist>len(out) or l<1:return None
                for _ in range(l):out.append(out[-dist])
    return bytes(out)
for p in itertools.product(range(1,15),range(0,6),range(-2,3),(0,1),(0,1),(0,1)):
    r=dec(*p)
    if r and len(r)==us and r.rstrip().endswith(b'</Root>'):print(p);print(r.decode('latin1'))
