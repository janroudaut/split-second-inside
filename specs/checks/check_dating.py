"""SPEC era-1: datable facts of the exe (they feed the "dig" sidebars of the review, docs/revue/fouilles.md).

  - PE link timestamp is 2010-05-05 (UTC), linker version 8.0 (Visual Studio 2005)
  - a build-info unit was compiled on "Apr 30 2010" at "18:18:39", configuration RELEASE
  - zlib 1.2.3 (1995-2005) is linked
  - the exe knows the Havok packfile content versions 5.0.0, 5.1.0 and 5.5.0 (all revision 1)
  - the C runtime is linked statically (no msvcr* import)
  - the retail files carry 2009-2010 modification dates
"""
import datetime
import os
import re
import struct
from common import GAME, check, done

d = open(GAME + "/SplitSecond.exe", "rb").read()
pe = struct.unpack_from("<I", d, 0x3C)[0]
stamp = datetime.datetime.fromtimestamp(struct.unpack_from("<I", d, pe + 8)[0], datetime.timezone.utc)
check("PE link timestamp is 2010-05-05", stamp.date() == datetime.date(2010, 5, 5), f"stamp={stamp:%F %T} UTC")
check("linker version is 8.0 (Visual Studio 2005)", (d[pe + 26], d[pe + 27]) == (8, 0), f"linker={d[pe + 26]}.{d[pe + 27]}")
has = lambda s: s in d
check("build-info strings 'Apr 30 2010', '18:18:39', 'RELEASE' exist", has(b"\0Apr 30 2010\0") and has(b"\x0018:18:39\0") and has(b"\0RELEASE\0"))
check("zlib 1.2.3 (1995-2005) is linked", has(b"deflate 1.2.3 Copyright 1995-2005") and has(b"inflate 1.2.3 Copyright 1995-2005"))
vers = sorted({m.group().decode() for m in re.finditer(rb"Havok-[0-9.]+-r[0-9]+", d)})
check("Havok content versions 5.0.0, 5.1.0 and 5.5.0 (r1) are known to the exe", vers == ["Havok-5.0.0-r1", "Havok-5.1.0-r1", "Havok-5.5.0-r1"], f"versions={vers}")
imports = set(re.findall(rb"(?i)msvcr[0-9a-z]*\.dll", d))
check("no msvcr*.dll import: the C runtime is linked statically", not imports, f"imports={imports}")
years = {datetime.datetime.fromtimestamp(os.path.getmtime(os.path.join(GAME, f))).year
         for f in ("SplitSecond.exe", "fmodex.dll", "binkw32.dll", "data/resident.ark")}
check("key files are dated 2010", years == {2010}, f"years={years}")
done()
