"""SPEC docs-1: the figures corrected in docs/01..22 agree with the checks and the data that supersede them.

Each figure is pinned twice: against its source (check text, extracted corpus, analysis table, exe) and against the
document that states it. A stale figure may remain in a document only on a line that says it was corrected.
"""
import glob
import os
import re
import struct
from common import GAME, ROOT, check, done


def read(p):
    return open(os.path.join(ROOT, p), encoding="utf-8").read()


def stale_only_corrected(path, pattern):
    """True when every line matching `pattern` also carries the word 'orrected'."""
    return all("orrected" in l for l in read(path).splitlines() if re.search(pattern, l))


c2 = read("specs/checks/check_chapter2.py")

# Archive contents (docs/03, docs/04): ground truth is check_chapter2.py
mag = "bin 13,539, r0108 12,361, IRDS 3,918, text 3,123, RDHS 1,280, CXF 1,280, SXET 1,230, w57 195, GFX 136"
check("check_chapter2 pins the magic counts", mag in c2)
d4 = read("docs/04-resource-contents.md")
check("docs/04 states every sniffed magic count", all(n in d4 for n in ("13,539", "12,361", "3,918", "3,123", "1,280", "1,230", "195", "136")))
check("docs/04: 37,113 entries, no 15,466 outside a correction note", "37,113 entries" in c2 and "37,113" in d4 and stale_only_corrected("docs/04-resource-contents.md", "15,466"))
check("docs/04: ~3,560 and 2,592 gone or corrected", "~3,560" not in d4 and stale_only_corrected("docs/04-resource-contents.md", "2,592"))
check("docs/04: 10,654 DDS headers as measured", "10,654 DDS headers" in c2 and "10,654" in d4)
d3 = read("docs/03-names-and-hashes.md")
check("check_chapter2 pins the unresolved counts (2,520, no powerplays family above 50)", "unresolved hashes (2,520)" in c2 and "powerplays IRDS" not in c2)
check("docs/03 states 48 / 20 / 25; 59 / 32 / 25, 2,646 / 2,601 / 1,615, 2,607 and 2,635 / 2,590 / 1,605 only in a correction or before line", "48 / 20 / 25" in d3 and stale_only_corrected("docs/03-names-and-hashes.md", "2,607|2,635 / 2,590 / 1,605|2,646 / 2,601 / 1,615|59 / 32 / 25"))
check("check_chapter2 pins 24,145 of 26,665 names (90.5 %), 2,520 unresolved, stream 6,998", all(t in c2 for t in ("24,145 of 26,665", "90.5 %", "unresolved hashes (2,520)", "stream 6,998")))
check("docs/03: 24,145 / 26,665 (90.5 %), 2,520 anonymous, stream group 6,998, resident 4,899, level 754; 22,692, 22,288, 9,132, 9,119, 8,114, 2,594 and 24,071 only on a correction or 'before' line",
      all(t in d3 for t in ("24,145 / 26,665 (90.5 %)", '"Still anonymous" : 2520', "| stream | 6,998 | 6,998 |", "| resident | 6,826 | 4,899 |", "| level | 1,313 | 754 |"))
      and stale_only_corrected("docs/03-names-and-hashes.md", "24,071|~6,990|9\\.7 %|\\b891 \\|") and "2,594 before the level rules" in d3 and "8,114 before the P11 rules" in d3 and "9,119 before the P18 rules" in d3 and "9,132 before the R1 rules" in d3 and "22,288 before the R7 names and the W3 rules" in d3 and "22,692 before the J24 rules" in d3)
check("docs/03 resident row follows the sniffed counts", "resident/seclusion text 749, SXET 153, CXF 223, RDHS 221, IRDS 220, r0108 218, bin 121" in c2 and "749 / 223 / 221 / 220 / 218 / 153 / 121" in d3)

d2 = read("docs/review/02-data-and-archives.md")
check("review/02: 24,145 of 26,665 (90.5 %), 23,964 exported, 2,520 unresolved, stream 6,998 / level 754 / resident 4,915 / powerplays 8,294; the old totals only on a correction or 'before' line",
      all(t in d2 for t in ("24,145 of 26,665", "90.5 %", "23,964", "**2,520**", "| 6,998 |", "| 754 |", "| 4,915 |", "| 8,294 |", "| 24 / 10 |"))
      and stale_only_corrected("docs/review/02-data-and-archives.md", "9\\.7 %|2,594 \\(|24,071"))
d34 = read("docs/34-level-crate.md")
check("docs/34 states the merge (8,114 names, stream 5,413), the P11 table (9,119) and the P18 table (9,132)", "8,114 names, stream group 8 -> 5,413" in d34 and "raised the table to 9,119 names" in d34 and "to 9,132 (13 resident names)" in d34)

# Shaders (docs/09, 11, 15, 18)
cxf = glob.glob(ROOT + "/out/**/*.cxf", recursive=True)
res = [f for f in cxf if "/out/resident/" in f]
check("1,271 .cxf files in out/, 925 in resident", (len(cxf), len(res)) == (1271, 925), (len(cxf), len(res)))
for d in ("09-rtti-and-ark-classes", "11-wasm-architecture", "15-original-game-architecture", "18-rust-skeleton"):
    p = f"docs/{d}.md"
    check(f"{d}: 1,271 shaders, 931 only on a correction line", "1,271" in read(p) and stale_only_corrected(p, r"\b931\b"))

# Byte order of r0108 (docs/17, docs/21, digs.md)
r0108 = read("tools/formats/r0108.py")
check("tools/formats/r0108.py has no big-endian read", not re.search(r"['\"]>|byteswap|\"big\"|'big'|\[::-1\]", r0108))
check("tools/formats/r0108.py stores u64 as two LE words, high first", "high word first" in r0108 and "wsw64" in r0108)
for p in ("docs/21-decision-registry.md", "docs/17-irds-r0108-formats.md", "docs/review/digs.md", "docs/QUESTIONS.md"):
    t = read(p)
    check(f"{p}: no uncorrected 'big-endian fields' / 'size big-endian'", stale_only_corrected(p, r"big-endian fields|size big-endian") and "word order" in t)

# PlayerLOD_ps3.params is a file the exe loads (docs/21)
exe = open(GAME + "/SplitSecond.exe", "rb").read()
pe = struct.unpack_from("<I", exe, 0x3C)[0]
nsec, opt = struct.unpack_from("<H", exe, pe + 6)[0], struct.unpack_from("<H", exe, pe + 20)[0]
base = struct.unpack_from("<I", exe, pe + 52)[0]
secs = [struct.unpack_from("<8sIIII", exe, pe + 24 + opt + 40 * k) for k in range(nsec)]


def va(off):
    for _n, vs, v, rs, ro in secs:
        if ro <= off < ro + max(rs, 0):
            return base + v + off - ro


s = exe.find(b"Resident(noassert)|Generic/Params/PlayerLOD_ps3.params")
check("the exe holds the path of PlayerLOD_ps3.params with a Resident(noassert) prefix, at 0xc17b50", s > 0 and va(s) == 0xC17B50, hex(va(s) or 0))
imm = struct.pack("<I", 0xC17B50)
site = [hex(va(m.start() + 1)) for m in re.finditer(b"\x68" + re.escape(imm), exe)]
check("one push of that path, immediate at 0x7b1577 (function 0x7b1540)", site == ["0x7b1577"], site)
pl = [f for f in glob.glob(ROOT + "/out/**/*", recursive=True) if "playerlod" in f.lower()]
check("out/ holds exactly one PlayerLOD file", len(pl) == 1, [os.path.basename(f) for f in pl])
check("docs/21 cites the load site, not 'a setting'", "0x7b1577" in read("docs/21-decision-registry.md") and "name of a setting" not in read("docs/21-decision-registry.md").replace("corrected from \"name of a setting\"", ""))

# wasm-bindgen CLI present in the project (docs/18, docs/21)
wb = os.path.join(ROOT, "ss/.tools/bin/wasm-bindgen")
check("ss/.tools/bin/wasm-bindgen exists and is executable", os.access(wb, os.X_OK))
d18 = read("docs/18-rust-skeleton.md")
check("docs/18 no longer says the CLI is missing", "Missing command" not in d18 and "permission to install the tool" not in d18)

# Vehicle kit wording (docs/12, check_vehicle_configs.py)
vc = read("specs/checks/check_vehicle_configs.py")
check("check_vehicle_configs docstring: tree B is not 'the Havok vehicle kit's data'", "vehicle kit's data" not in vc and "never constructed" in vc)
check("check_havok_usage pins 14 kit classes; docs/12 says 14 on the 13-class line", "the 14 of the vehicle kit" in read("specs/checks/check_chapter6.py") and "corrected: 14" in read("docs/12-havok.md"))

# Analysis tables and RTTI (docs/07, 09)
rows = {f: sum(1 for _ in open(f"{ROOT}/analysis/{f}", encoding="latin-1")) - 1 for f in ("functions.tsv", "strings.tsv")}
check("analysis/functions.tsv 45,679 rows, strings.tsv 25,005", rows == {"functions.tsv": 45679, "strings.tsv": 25005}, rows)
check("docs/07 states 45,679 next to the 46,008 session figure", "45,679" in read("docs/07-ghidra-confirms-lzss.md") and "orrected" in read("docs/07-ghidra-confirms-lzss.md"))
rt = [l.split()[0] for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")]
check("rtti-all.txt: 4,552 vtable lines, 2,930 distinct names, 3,149 in its summary line", (len(rt), len(set(rt))) == (4552, 2930) and "3149 RTTI names; 4552 vtables" in read("analysis/rtti-all.txt"), (len(rt), len(set(rt))))
d9 = read("docs/09-rtti-and-ark-classes.md")
check("docs/09 explains 3,149 against 2,930", "3,149" in d9 and "2,930" in d9)

# JobStream (docs/21) and the XInput reading of docs/01
mem = read("specs/checks/check_memory.py")
check("check_memory pins 10 base + 7 generic JobStream classes", "10 base classes" in mem and "7 GenericImpl" in mem)
check("docs/21 says 17 JobStream classes", "17 RTTI classes" in read("docs/21-decision-registry.md") and stale_only_corrected("docs/21-decision-registry.md", r"\b11 classes"))
check("check_input pins a single XInput ordinal (vibration)", "a single XInput ordinal (3)" in read("specs/checks/check_input.py"))
check("docs/01: 'already speaks XInput' only as a corrected first reading", stale_only_corrected("docs/01-first-contact.md", "already speaks XInput"))
done()
