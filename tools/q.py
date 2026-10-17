"""Offline queries on analysis/*.tsv: q.py callers 0xADDR | callees 0xADDR | str REGEX | fn 0xADDR
SQLite (python3 tools/db/build.py first): q.py xrefs 0xADDR (calls, jumps, immediates, absolute operands) | q.py sql "SELECT ..." (tables functions, calls, strings, insns, xrefs)"""
import sys,csv,re,struct,bisect,collections
A='analysis/'
def hx(v):
    try:return int(v,16)
    except ValueError:return None
fns=[(hx(r[0]),r[1],int(r[2])) for r in list(csv.reader(open(A+'functions.tsv'),delimiter='\t'))[1:] if hx(r[0]) is not None]
fns.sort();starts=[f[0] for f in fns]
def owner(a):
    i=bisect.bisect_right(starts,a)-1
    if i<0:return None
    s,n,sz=fns[i]
    return s if a<s+max(sz,1) else s
def edges():
    return [(hx(a),hx(b)) for a,b in list(csv.reader(open(A+'calls.tsv'),delimiter='\t'))[1:] if hx(a) is not None and hx(b) is not None]
def xref_dword(v):
    d=open("/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe",'rb').read()
    t=d[0x1000:0x1000+0x799f91];p=struct.pack('<I',v);i=0;out=[]
    while True:
        i=t.find(p,i)
        if i<0:return out
        out.append(0x401000+i);i+=1
if __name__=='__main__':
    c=sys.argv[1];x=sys.argv[2]
    if c in('sql','xrefs'):
        import sqlite3,os
        if not os.path.exists(A+'analysis.sqlite'):sys.exit('missing analysis/analysis.sqlite: run python3 tools/db/build.py')
        db=sqlite3.connect(A+'analysis.sqlite')
        q=x if c=='sql' else "select printf('%x',x.src),x.kind,printf('%x',f.addr) from xrefs x left join functions f on f.addr=(select max(addr) from functions where addr<=x.src) where x.dst="+str(int(x,16))
        for r in db.execute(q):print(*r,sep='\t')
        sys.exit()
    if c=='callers':
        t=int(x,16);print(*['%x'%a for a,b in edges() if b==t])
    elif c=='callees':
        t=int(x,16);print(*['%x'%b for a,b in edges() if a==t])
    elif c=='refs':
        for a in xref_dword(int(x,16)):print('%x in fn %x'%(a,owner(a) or 0))
    elif c=='str':
        for r in list(csv.reader(open(A+'strings.tsv'),delimiter='\t'))[1:]:
            if re.search(x,r[1],re.I):print(r[0],repr(r[1][:90]),r[2])
