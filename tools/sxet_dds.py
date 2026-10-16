"""Cuts the DDS textures embedded in `.sxet` containers.

A DDS texture is located by its magic and sized from the header fields below
(all little-endian u32 unless noted; offsets from the start of "DDS "):

  byte   0       1       2       3
       +-------+-------+-------+-------+
  +0   |    magic "DDS " (0x20534444)   |
  +4   |    header size = 124           |
  +12  |    height                      |
  +16  |    width                       |
  +28  |    mip count (0 = 1)           |
  +84  |    FourCC: DXT1/2/3/4/5, or 0  |  0 = uncompressed (not extracted)
  +128 |    pixel data, all mips        |  block size 8 (DXT1) or 16 bytes per 4x4 block
       +-------+-------+-------+-------+
"""
import sys,struct,glob,os
src,dst=sys.argv[1:3]
os.makedirs(dst,exist_ok=True)
fmt={}
n=0
for p in glob.glob(src+'/**/*.sxet',recursive=True):
    d=open(p,'rb').read();i=0;k=0
    while True:
        i=d.find(b'DDS \x7c\x00\x00\x00',i)
        if i<0:break
        h,w=struct.unpack_from('<II',d,i+12);cc=d[i+84:i+88]
        mips=struct.unpack_from('<I',d,i+28)[0]
        bs={b'DXT1':8,b'DXT3':16,b'DXT2':16,b'DXT4':16,b'DXT5':16}.get(cc)
        size=None
        if bs:
            size=0;a,b=w,h
            for _ in range(max(mips,1)):size+=max(1,(a+3)//4)*max(1,(b+3)//4)*bs;a=max(1,a//2);b=max(1,b//2)
        end=i+128+size if size else None
        fmt[cc]=fmt.get(cc,0)+1
        if end and end<=len(d):
            open(f'{dst}/{os.path.basename(p)[:-5]}_{k}.dds','wb').write(d[i:end]);n+=1
        k+=1;i+=4
print(n,'dds',fmt)
