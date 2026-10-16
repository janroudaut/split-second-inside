import struct,sys
d=open(sys.argv[1],'rb').read()
ns=struct.unpack_from('<I',d,0x14)[0]
S=[]
for i in range(ns):
    a=0x40+i*0x30
    name=d[a:a+19].split(b'\0')[0].decode()
    v=struct.unpack_from('<7I',d,a+0x14)
    S.append((name,)+v)
def tab(s,f,t,n):
    out=[];p=s[1]+f
    while p+4*n<=s[1]+t:
        x=struct.unpack_from('<%dI'%n,d,p)
        if x[0]==0xffffffff:break
        out.append(x);p+=4*n
    return out
P={}
for i,s in enumerate(S):
    for a,b in tab(s,s[2],s[3],2):P[(i,a)]=(i,b)
    for a,sec,b in tab(s,s[3],s[4],3):P[(i,a)]=(sec,b)
V={}
for i,s in enumerate(S):
    for a,c,o in tab(s,s[4],s[5],3):V[(i,a)]=o
def cs(sec,o):
    b=d[S[sec][1]+o:];return b[:b.index(0)].decode()
def hexd(sec,off,n):
    b=d[S[sec][1]+off:S[sec][1]+off+n]
    for k in range(0,n,4):
        w=struct.unpack_from('<I',b,k)[0]
        t=P.get((sec,off+k))
        print('  +%02x %08x %s'%(k,w,('-> %s'%(t,)) if t else ''))
if __name__=='__main__':
    shown=0
    for (s,o) in sorted(V):
        if s==1 and shown<3:
            print(s,hex(o),V[(s,o)]);hexd(s,o,0x30);shown+=1
    print(cs(1,48),cs(1,144));hexd(1,64,0x30); hexd(1,160,0x30); hexd(1,368,0x40)
