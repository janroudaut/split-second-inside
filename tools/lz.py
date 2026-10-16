def lzss(src,us,r0=4078,fill=0x20,thr=2):
    ring=bytearray([fill])*4096;r=r0;out=bytearray();i=0
    while i<len(src) and len(out)<us:
        f=src[i];i+=1
        for b in range(8):
            if len(out)>=us or i>=len(src):break
            if f>>b&1:
                c=src[i];i+=1;out.append(c);ring[r]=c;r=(r+1)&4095
            else:
                if i+1>=len(src):break
                p=src[i]|(src[i+1]&0xf0)<<4;n=(src[i+1]&15)+thr+1;i+=2
                for k in range(n):
                    c=ring[(p+k)&4095];out.append(c);ring[r]=c;r=(r+1)&4095
    return bytes(out)
