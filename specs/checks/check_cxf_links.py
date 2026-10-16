"""SPEC data-3: CXF files are the compiled shader bytecode of RDHS blocks, and all of it is D3D9 Shader Model 3.

  - every .cxf starts with `CXF\\0`, version 2, then a length-prefixed `0x...` id at 0x14
  - that id is the name of an RDHS block of the same archive (this is why the RDHS `SRDS` sections are always empty:
    the bytecode is stored outside, in the CXF)
  - every .cxf contains D3D9 version tokens vs_3_0 and ps_3_0 and none of vs_2_0 / ps_2_0
  - no platform-specific bytecode (PS3 / Xbox 360) is present in this PC data set
"""
import collections
import os
import struct
import sys
from common import ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import rdhs  # noqa: E402
from fcommon import OUT, files  # noqa: E402


def scope(f):
    return os.path.relpath(os.path.dirname(os.path.dirname(f)), OUT)


blocks = collections.defaultdict(set)
for f in files("rdhs"):
    for b in rdhs.parse(open(f, "rb").read())["blocks"]:
        blocks[scope(f)].add(b["name"])
cxf = files("cxf")
bad_magic = bad_ver = no_block = bad_tokens = 0
for f in cxf:
    d = open(f, "rb").read()
    if d[:4] != b"CXF\0":
        bad_magic += 1
        continue
    ver, _size, _x, slen = struct.unpack_from("<4I", d, 4)
    bad_ver += ver != 2
    ident = d[0x14:0x14 + slen - 1].decode("latin1")
    no_block += ident not in blocks[scope(f)]
    has = lambda t: t in d
    ok = has(b"\x00\x03\xfe\xff") and has(b"\x00\x03\xff\xff") and not has(b"\x00\x02\xfe\xff") and not has(b"\x00\x02\xff\xff")
    bad_tokens += not ok
check("1271 CXF files", len(cxf) == 1271, f"count={len(cxf)}")
check("every CXF has the magic and version 2", bad_magic == 0 and bad_ver == 0, f"bad_magic={bad_magic}, bad_version={bad_ver}")
check("every CXF id is an RDHS block name of the same archive", no_block == 0, f"unmatched={no_block}")
check("every CXF holds vs_3_0 and ps_3_0 tokens and no SM2 token", bad_tokens == 0, f"violations={bad_tokens}")
done()
