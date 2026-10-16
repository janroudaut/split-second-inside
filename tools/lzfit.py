import itertools,struct
D="/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/data/frontendpowerplays.ark"
d=open(D,'rb').read()
def entry(off,cs):
    us=struct.unpack_from('<I',d,off)[0]; return us,d[off+4:off+cs]
def dec(src,us,lb,lmin,dmin,lowlen,swap):
    out=bytearray();i=0
    while i<len(src) and len(out)<us:
        f=src[i];i+=1
        for b in range(8):
            if len(out)>=us:break
            if f>>b&1:
                out.append(src[i]);i+=1
            else:
                if i+1>=len(src)+0:return None
                t=src[i]|src[i+1]<<8;i+=2
                if lowlen: l=(t&((1<<lb)-1))+lmin;dist=(t>>lb)+dmin
                else: dist=(t&((1<<(16-lb))-1))+dmin;l=(t>>(16-lb))+lmin
                if dist<=0 or dist>len(out):return None
                for _ in range(l):out.append(out[-dist])
    return bytes(out)
