"""SPEC tools-1: the TweakVar system, the `.params` text format and the debug menus (docs/review/13-internal-tools.md).

Measured on the exe bytes (capstone disassembly, PE sections, initializer table), analysis/rtti-*.txt/tsv and the extracted .params files:
  - registry: node classes (vtables = RTTI), node layout (+4 pointer to the live variable, +8/+0xc range), typed registrars, singleton 0xd6fca8
  - census: call sites of the registrars, static (initializer table 0xb9b570..0xba0184) vs constructor-time registrations
  - setters write straight through the node pointer (no clamp), lookup by name returns silently on a miss
  - `.params`: lexer token names (18, unreferenced table), file grammar, "group/name" = registered name, file range == registered range
  - Oats serialisers, NServer::TweakSystem family (Catnip/LiveUpdate), debug menu, `Cheats/qa_menus` gate
"""
import collections
import csv
import os
import re
import struct
import sys

import capstone
from common import GAME, ROOT, check, done, out_walk

exe = open(GAME + "/SplitSecond.exe", "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
pe = struct.unpack_from("<I", exe, 0x3C)[0]
nsec = struct.unpack_from("<H", exe, pe + 6)[0]
opt = struct.unpack_from("<H", exe, pe + 20)[0]
SECS = {}
for i in range(nsec):
    o = pe + 24 + opt * 1 + 40 * i
    nm = exe[o:o + 8].rstrip(b"\0").decode()
    vs, va, rs, ro = struct.unpack_from("<IIII", exe, o + 8)
    SECS[nm] = (0x400000 + va, vs, rs, ro)


def off(va):
    for a, vs, rs, ro in SECS.values():
        if a <= va < a + min(vs, rs) if rs else False:
            return ro + va - a
    return None


def u32(va):
    return struct.unpack_from("<I", exe, off(va))[0]


def cstr(va):
    o = off(va)
    if o is None:
        return None
    e = exe.find(b"\0", o, o + 400)
    s = exe[o:e]
    return s.decode("latin1") if s and all(32 <= c < 127 for c in s) else None


def dis(va, n):
    o = off(va)
    return [(i.address, i.mnemonic, i.op_str) for i in md.disasm(exe[o:o + n], va)]


def text(va, n):
    return [f"{m} {o}".strip() for _, m, o in dis(va, n)]


sizes = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}


def fn(va):
    return text(va, sizes[va])


rtti = {}
for line in open(os.path.join(ROOT, "analysis/rtti-all.txt")):
    p = line.split()
    if len(p) == 4 and p[0].startswith(".?AV") and p[2] != p[3]:
        rtti.setdefault(p[0], int(p[3], 16))
hier = {r[0]: (r[1] if len(r) > 1 else "") for r in list(csv.reader(open(os.path.join(ROOT, "analysis/rtti-hierarchy.tsv")), delimiter="\t"))[1:]}
vt_slots = lambda va, n: [u32(va + 4 * i) for i in range(n)]

# ---------------------------------------------------------------- A. node classes and typed registrars
REGISTRARS = {  # registrar -> (RTTI class, node size)
    0x487A20: (".?AV?$NumericTweakNode@HH@TweakVar@@", 0x10), 0x487A80: (".?AV?$NumericTweakNode@IH@TweakVar@@", 0x10),
    0x487AE0: (".?AV?$NumericTweakNode@MM@TweakVar@@", 0x10), 0x487B40: (".?AVBoolTweakNode@TweakVar@@", 8),
    0x487B90: (".?AVEnumTweakNode@TweakVar@@", 0x10), 0x487C50: (".?AVStringTweakNode@TweakVar@@", 8),
    0x487BF0: (".?AVFloatListTweakNode@TweakVar@@", 0x10), 0x488620: (".?AVDataCurveTweakNode@TweakVar@@", None),
    0x488050: (".?AVBinCurveTweakNode@?A0x1d0ac16a@TweakVar@@", None),
}
ok_all, bad = True, []
for r, (cls, size) in REGISTRARS.items():
    t = fn(r)
    vt = rtti[cls]
    good = f"mov dword ptr [eax], {vt:#x}" in t and "call 0x489a30" in t and (size is None or f"push {size:#x}" in t or f"push {size}" in t)
    if not good:
        bad.append(hex(r))
check("9 typed registrars: allocate a node, store the vtable of the matching TweakVar RTTI class, hand (name, node) to 0x489a30", not bad, f"bad={bad}")
check("every registrar class derives from TweakVar::TweakNode (RTTI hierarchy) and the abstract TweakNode has 0x75660c in slot 1",
      all(hier[c[4:-2]].split(",")[0] == "TweakNode@TweakVar" for c, _ in REGISTRARS.values())
      and u32(rtti[".?AVTweakNode@TweakVar@@"] + 4) == 0x75660C, "")
flt = fn(0x487AE0)
check("float node layout: +0 vtable, +4 pointer to the live variable (arg 2), +8 and +0xc = the two range floats (args 3 and 4)",
      "mov dword ptr [eax + 4], ecx" in flt and "fstp dword ptr [eax + 8]" in flt and "fstp dword ptr [eax + 0xc]" in flt
      and flt.index("fld dword ptr [esp + 0x10]") < flt.index("fstp dword ptr [eax + 8]") < flt.index("fstp dword ptr [eax + 0xc]"))
boolr = fn(0x487B40)
check("bool node is 8 bytes: vtable + pointer; no range", "push 8" in boolr and "mov dword ptr [eax + 4], ecx" in boolr and not any("[eax + 8]" in x for x in boolr))
reg = fn(0x487300)
ctor = fn(0x4898A0)
check("registry singleton: 0x487300 allocates 0x20 bytes and runs 0x4898a0, which stores `this` in the global 0xd6fca8",
      "push 0x20" in reg and "call 0x4898a0" in reg and "mov dword ptr [0xd6fca8], esi" in ctor)
check("0x4898a0 also builds the 8-byte TweakVar::BlimeyTweakSystem (RTTI vtable) and appends it to the global list returned by 0x41dd80",
      "push 8" in ctor and f"mov dword ptr [eax], {rtti['.?AVBlimeyTweakSystem@TweakVar@@']:#x}" in ctor and "call 0x41dd80" in ctor
      and fn(0x41DD80)[-2] == "mov eax, 0xd676c0")
reg_fn = fn(0x489A30)
ci = [i for i, x in enumerate(reg_fn) if x.startswith("call")]
check("registration (0x489a30) = call 0x406400 ... 0x489fb0 ... 0x406420: the insertion is bracketed by the pair 0x406400 / 0x406420",
      [reg_fn[i] for i in ci][:3] == ["call 0x406400", "call 0x489fb0", "call 0x406420"])
check("lookup by name 0x489b30 is bracketed by the same pair 0x406400 / 0x406420", [x for x in fn(0x489B30) if x.startswith("call")][:3] == ["call 0x406400", "call 0x48a0d0", "call 0x406420"])
setf, setrng, seti = fn(0x487540), fn(0x487600), fn(0x4877A0)
check("setters write straight through the node pointer, without comparison: float 0x487540, int 0x4877a0, bool 0x487890",
      setf == ["mov eax, dword ptr [ecx + 4]", "fld dword ptr [esp + 0x10]", "fstp dword ptr [eax]", "ret 0x14"]
      and seti == ["mov eax, dword ptr [ecx + 4]", "mov ecx, dword ptr [esp + 0x10]", "mov dword ptr [eax], ecx", "ret 0x14"]
      and fn(0x487890) == ["mov eax, dword ptr [ecx + 4]", "mov cl, byte ptr [esp + 0x10]", "mov byte ptr [eax], cl", "ret 0x14"])
check("range setters 0x487600 / 0x4877e0 only rewrite +8 / +0xc (the range is mutable after registration)",
      setrng == ["fld dword ptr [esp + 0x10]", "fstp dword ptr [ecx + 8]", "fld dword ptr [esp + 0x14]", "fstp dword ptr [ecx + 0xc]", "ret 0x14"]
      and fn(0x4877E0)[2:4] == ["mov dword ptr [ecx + 8], eax", "mov dword ptr [ecx + 0xc], edx"])
exp = fn(0x4874F0)
check("float export slot 1 (0x4874f0) calls the visitor's slot +0x24 with (2 caller arguments, +8, +0xc, value read through the pointer, -1) on the stack",
      exp[2:4] == ["mov esi, dword ptr [eax + 4]", "fld dword ptr [esi]"] and "mov edx, dword ptr [edx + 0x24]" in exp
      and exp[7:13] == ["push -1", "sub esp, 0xc", "fstp dword ptr [esp + 8]", "fld dword ptr [eax + 0xc]", "fstp dword ptr [esp + 4]", "fld dword ptr [eax + 8]"]
      and exp[14] == "fstp dword ptr [esp]" and exp[-3] == "call edx")
vtf, vti = vt_slots(rtti[".?AV?$NumericTweakNode@MM@TweakVar@@"], 8), vt_slots(rtti[".?AV?$NumericTweakNode@HH@TweakVar@@"], 8)
check("float and int nodes expose the same 8 slots: [dtor, export, ~, ~, set-from-int, set-range-from-int, set-from-float, set-range-from-float]",
      vtf[4:8] == [0x487530, 0x4879E0, 0x487540, 0x487600] and vti[4:8] == [0x4877A0, 0x4877E0, 0x487550, 0x487800] and vtf[0] == vti[0] == 0x4878A0)
bl = vt_slots(rtti[".?AVBlimeyTweakSystem@TweakVar@@"], 16)
sl = {0x489D00: 0x10, 0x489D50: 0x14, 0x489DA0: 0x18, 0x489DF0: 0x1C, 0x489CC0: 0x0C}
okb = True
for f_, slot in sl.items():
    t = fn(f_)
    okb &= t[:2] == ["cmp dword ptr [0xd6fca8], 0", "jne " + t[1].split()[1]] and "call 0x489b30" in t and f"mov edx, dword ptr [edx + {slot:#x}]" in t \
        and any(x.startswith("je") for x in t[t.index("call 0x489b30"):t.index("call 0x489b30") + 3])
check("BlimeyTweakSystem methods (0x489cc0, 0x489d00, 0x489d50, 0x489da0, 0x489df0): lazy registry, lookup by name, silent return on a miss, then a typed node slot (+0xc/+0x10/+0x14/+0x18/+0x1c)",
      okb and bl[5] == 0x489D00 and bl[7] == 0x489D50 and bl[8] == 0x489DA0 and bl[10] == 0x489DF0 and bl[2] == 0x489CC0)

# ---------------------------------------------------------------- B. census of registrations
tab = [u32(va) for va in range(0xB9B570, 0xBA0184, 4)]
check("C++ initializer table 0xb9b570..0xba0184: 4869 function pointers, all inside 0xb662d0..0xb94800 (sorted)",
      len(tab) == 4869 and min(tab) == 0xB662D0 and max(tab) == 0xB94800 and tab == sorted(tab), f"n={len(tab)}")
check("the table is delimited: dword before is not a code pointer, dword after is not a code pointer",
      not 0xB60000 <= u32(0xB9B570 - 4) < 0xB95000 and not 0xB60000 <= u32(0xBA0184) < 0xB95000)
text_sec = exe[0x1000:0x1000 + 0x799F91]
ALL = {0x487A20: "int", 0x487A80: "uint", 0x487AE0: "float", 0x487B40: "bool", 0x487B90: "enum", 0x487C50: "string", 0x487BF0: "floatlist",
       0x488050: "bincurve", 0x488620: "datacurve", 0x489300: "color", 0x489360: "action", 0x489440: "boolaction", 0x488CF0: "meta", 0x488990: "node"}
sites = collections.defaultdict(list)
for m in re.finditer(rb"(?=\xe8(....))", text_sec, re.S):
    a = 0x401000 + m.start()
    t_ = (a + 5 + struct.unpack("<i", m.group(1))[0]) & 0xFFFFFFFF
    if t_ in ALL:
        sites[t_].append(a)
static = lambda a: 0xB662D0 <= a < 0xB80000
tot = sum(len(v) for v in sites.values())
st = sum(1 for v in sites.values() for a in v if static(a))
cnt = {ALL[t_]: (len(v), sum(1 for a in v if static(a))) for t_, v in sites.items()}
print("   sites by kind (all, static):", dict(sorted(cnt.items())))
check("call sites of the 14 registrar entry points: all / in the static-init region 0xb662d0..0xb80000", tot > 5000 and st > 1300, f"all={tot}, static={st}")
names_static, names_dyn = set(), set()
# every static site lies in a function that is an initializer-table entry (no ret between entry and call)
tabset = sorted(set(tab))
import bisect
bad = 0
for v in sites.values():
    for a in v:
        if not static(a):
            continue
        e = tabset[bisect.bisect_right(tabset, a) - 1]
        if any(x[1] == "ret" for x in dis(e, a - e)):
            bad += 1
check("every static registration call lies in a function whose start is an initializer-table entry (runs unconditionally before WinMain)", bad == 0, f"violations={bad}")
for t_, v in sites.items():
    for a in v:
        if text_sec[a - 5 - 0x401000] == 0x68:
            s_ = cstr(struct.unpack_from("<I", text_sec, a - 4 - 0x401000)[0])
            if s_ and "/" in s_:
                (names_static if static(a) else names_dyn).add((ALL[t_], s_))
nm_s = {s for _, s in names_static}
nm_d = {s for _, s in names_dyn}
print(f"   literal path names: static={len(nm_s)} dynamic={len(nm_d)} union={len(nm_s | nm_d)}")
EXPECT = {"action": (85, 45), "bincurve": (1, 0), "bool": (1501, 502), "boolaction": (10, 0), "color": (94, 23), "datacurve": (91, 0), "enum": (29, 12),
          "float": (3086, 633), "floatlist": (1, 0), "int": (302, 83), "meta": (36, 26), "node": (44, 10), "string": (118, 26), "uint": (17, 2)}
check("census of call sites per registrar (all, static-init region): matches the table of the chapter", cnt == EXPECT, cnt)
ins_cs = list(md.disasm(exe[0xB662D0 - 0x400000:0xB80000 - 0x400000], 0xB662D0))
cs_cnt = collections.Counter(ALL[int(i.op_str, 16)] for i in ins_cs if i.mnemonic == "call" and i.op_str.startswith("0x") and int(i.op_str, 16) in ALL)
check("a linear disassembly of the static region finds the same static call counts as the byte scan (no false positive, no miss)",
      all(cs_cnt[k] == v[1] for k, v in EXPECT.items()), dict(cs_cnt))
check("static registrations carry literal path names (push imm32 right before the call)", len(nm_s) == 1248 and len(nm_d) == 1409 and len(nm_s | nm_d) == 2656, f"static={len(nm_s)}, dynamic={len(nm_d)}, union={len(nm_s | nm_d)}")
pre = collections.Counter(n.split("/")[0] for n in nm_s | nm_d)
print("   literal names by top-level group:", pre.most_common(25))
print("   names with 'NN;' prefix:", sum(1 for n in nm_s | nm_d if re.search(r"/\d+[a-z]?;", n)))

# ---------------------------------------------------------------- C. .params files <-> registered names
files = []
for dp, _d, fs in out_walk(os.path.join(ROOT, "out")):
    for f in fs:
        p = os.path.join(dp, f)
        with open(p, "rb") as fh:
            if fh.read(11) == b"!directory:":
                files.append(p)
ASSIGN = re.compile(r"^(?:\t|    )('(?:[^'\\]|\\.)*'|[^\s=]+) = (.*?);\s*$")
GROUP = re.compile(r"^\t?[^\t:'][^:]*:$")
RANGE = re.compile(r"\((-?[\d.e+-]+), (-?[\d.e+-]+)\)$")
QUOTED = re.compile(r"'(?:[^'\\]|\\.)*'")
rows = []  # (file, full name, value text, range or None)
vkinds, punct, nprefix = collections.Counter(), collections.Counter(), 0
for p in files:
    g = None
    for line in open(p, encoding="latin1").read().replace("\r", "").split("\n"):
        if line.startswith("!directory:"):
            g = None
            continue
        if GROUP.match(line) and not line.startswith(("\t'", "    ")):
            g = line.strip()[:-1].strip("/")
            continue
        m = ASSIGN.match(line)
        if not m or g is None:
            continue
        nm = m.group(1)
        nm = nm[1:-1] if nm.startswith("'") else nm
        body = m.group(2)
        r = RANGE.search(body)
        val = body[:r.start()].strip() if r else body.strip()
        rows.append((p, g + "/" + nm, val, (float(r.group(1)), float(r.group(2))) if r else None))
        for ch in QUOTED.sub("", body):
            if not ch.isalnum() and ch not in " ._-+":
                punct[ch] += 1
        if re.match(r"^\d+[a-z]?;", nm):
            nprefix += 1
        vkinds["empty" if val == "" else "bool" if val in ("true", "false") else "array" if val.startswith("[") else "quoted" if val.startswith("'")
               else "int" if re.fullmatch(r"-?\d+", val) else "float" if re.fullmatch(r"-?[\d.]+(?:e[+-]?\d+)?", val) else "bare"] += 1
registered = nm_s | nm_d
hit = [r for r in rows if r[1] in registered]
hit_names = {r[1] for r in hit}
print(f"   files={len(files)} assignments={len(rows)} matched_lines={len(hit)} matched_names={len(hit_names)} in_files={len({r[0] for r in hit})}")
check("the .params 'group/name' (group without its leading slash, name with its 'NN;' prefix kept) is a registered tweak name",
      len(hit) > 5000 and len(hit_names) > 300, f"lines={len(hit)}, distinct names={len(hit_names)}, files={len({r[0] for r in hit})}")
tops = collections.Counter(n.split("/")[0] for n in hit_names)
print("   matched names by top-level group:", tops.most_common(12))
print(f"   value kinds: {dict(vkinds)}; names with 'NN;' prefix (lines): {nprefix}")
# registered ranges (static int/float sites): value pushed / loaded just before the call
ins_s = list(md.disasm(exe[0xB662D0 - 0x400000:0xB80000 - 0x400000], 0xB662D0))
f32 = lambda va: struct.unpack_from("<f", exe, off(va))[0]
rng = {}
for k, i in enumerate(ins_s):
    if i.mnemonic == "call" and i.op_str in ("0x487a20", "0x487ae0"):
        w = ins_s[max(0, k - 12):k]
        for q in range(len(w) - 1, -1, -1):
            if w[q].mnemonic in ("ret", "int3"):
                w = w[q + 1:]
                break
        pu = [x.op_str for x in w if x.mnemonic == "push"]
        nm = cstr(int(pu[-1], 16)) if pu and pu[-1].startswith("0x") else None
        if nm is None:
            continue
        if i.op_str == "0x487a20":
            mn, mx = int(pu[-3], 16), int(pu[-4], 16)
            rng[nm] = tuple(v - (1 << 32) if v >= 1 << 31 else v for v in (mn, mx))
        else:
            fl = [x for x in w if x.mnemonic in ("fld", "fld1", "fldz")]
            if len(fl) >= 2:
                v = lambda x: 1.0 if x.mnemonic == "fld1" else 0.0 if x.mnemonic == "fldz" else f32(int(re.search(r"0x([0-9a-f]+)\]", x.op_str).group(1), 16))
                rng[nm] = (v(fl[1]), v(fl[0]))
rl = [(r[1], r[3], rng[r[1]]) for r in hit if r[3] and r[1] in rng]
same = [x for x in rl if all(abs(a - b) <= 1e-4 * max(1, abs(b)) for a, b in zip(x[1], x[2]))]
diff = {x[0] for x in rl if x not in same}
print(f"   range lines compared={len(rl)} equal={len(same)} names={len({x[0] for x in rl})} differing names={len(diff)}")
check("the (min, max) written in the files equals the range given to the static int/float registrar, for at least 95% of the compared lines",
      len(rl) > 3000 and len(same) / len(rl) >= 0.95, f"compared={len(rl)}, equal={len(same)}, names={len({x[0] for x in rl})}, differing names={len(diff)}")
un = collections.Counter(r[1].split("/")[0] for r in rows if r[1] not in registered)
print("   unmatched lines by top-level group:", un.most_common(14))

# ---------------------------------------------------------------- D. grammar and lexer tokens
TOKS = [cstr(u32(va)) for va in range(0xD5E608, 0xD5E64C + 4, 4)]
check("18 lexer token names (TOK_EOF .. TOK_STATE_NONE) form a pointer table at 0xd5e608..0xd5e64c",
      TOKS == ["TOK_EOF", "TOK_BANG", "TOK_COMMA", "TOK_COLON", "TOK_SEMICOLON", "TOK_SQUARE_OPEN", "TOK_SQUARE_CLOSE", "TOK_ROUND_OPEN", "TOK_ROUND_CLOSE",
               "TOK_EQUALS", "TOK_DIRECTORY", "TOK_STRING", "TOK_QUOTED_STRING", "TOK_INT", "TOK_FLOAT", "TOK_TOO_LONG", "TOK_ERROR", "TOK_STATE_NONE"], TOKS)
refs = [va for va in range(0xD5E600, 0xD5E654) if struct.pack("<I", va) in exe]
check("no dword of the exe points into that table: it is not read by any code (dead data in the commercial build)", refs == [], f"refs={refs}")
dpos = [m.start() for m in re.finditer(b"directory", exe.lower())]
check("the exe has no '!directory' literal: 'directory' occurs only inside the token name, 'Root directory: %s', 'directory.txt'-style API/log strings (no '!directory:' format)",
      b"!directory" not in exe and b"TOK_DIRECTORY\0" in exe and not any(exe[p - 1:p] == b"!" for p in dpos), f"occurrences={len(dpos)}")
KINDS = [re.compile(r"^!directory: /.*$"), GROUP, ASSIGN, re.compile(r"^\t?$")]
bad = tot_l = 0
for p in files:
    for line in open(p, encoding="latin1").read().replace("\r", "").split("\n"):
        tot_l += 1
        bad += not any(k.match(line) for k in KINDS)
check("every line of the .params files is a directory line, a group header, an assignment or blank", bad == 0, f"files={len(files)}, lines={tot_l}, bad={bad}")
check("outside quotes, the only punctuation inside assignment bodies is ( ) , [ ] (the 5 TOK_ROUND/SQUARE/COMMA kinds); bang, colon, equals, semicolon are structural",
      set(punct) == set("(),[]"), dict(punct))
print("   value kinds:", dict(vkinds))
check("only 385 of the 2656 literal tweak names occur in shipped .params files (the rest is reachable only from tools or menus)",
      len(hit_names) == 385 and len(registered) == 2656, f"{len(hit_names)} / {len(registered)}")
bare = collections.Counter(r[2] for r in rows if not (re.fullmatch(r"-?[\d.]+(?:e[+-]?\d+)?", r[2]) or r[2] in ("true", "false", "") or r[2][:1] in "['"))
print("   bare words (top):", bare.most_common(8), " distinct:", len(bare))
check("values are of 7 kinds only: float, bool, quoted string, int, empty, array, bare word", set(vkinds) == {"float", "bool", "quoted", "int", "empty", "array", "bare"}, dict(vkinds))

# ---------------------------------------------------------------- E. Oats serialisers, NServer family, debug menus
oats = {k: hier[k] for k in hier if k.startswith("cSerialise") and k.endswith("@Oats")}
check("Oats::cSerialiseTweakVar, cSerialiseBIN, cSerialiseXML all derive from Oats::cSerialise", len(oats) == 4 and all(v == "cSerialise@Oats" for k, v in oats.items() if k != "cSerialise@Oats"), oats)
starts = sorted(sizes)


def owner(a):
    i = bisect.bisect_right(starts, a) - 1
    return starts[i]


def ser_callers(cls):
    vt = rtti[cls]
    fs_ = {owner(0x401000 + m.start()) for m in re.finditer(re.escape(struct.pack("<I", vt)), text_sec)}
    own = set()
    for i in range(40):
        x = u32(vt + 4 * i)
        if not 0x401000 <= x < 0xB9B000:
            break
        own.add(x)
    ec_ = collections.defaultdict(set)
    for r in list(csv.reader(open(os.path.join(ROOT, "analysis/calls.tsv")), delimiter="\t"))[1:]:
        try:
            ec_[int(r[1], 16)].add(int(r[0], 16))
        except ValueError:
            pass
    return sorted(c for f in fs_ for c in ec_[f] if c not in own and c not in fs_ and c < 0xB00000), ec_


cs_tv, ec = ser_callers(".?AVcSerialiseTweakVar@Oats@@")
cs_bin, _ = ser_callers(".?AVcSerialiseBIN@Oats@@")
cs_xml, _ = ser_callers(".?AVcSerialiseXML@Oats@@")
print("   callers (below 0xb00000) of cSerialiseTweakVar / BIN / XML:", len(set(cs_tv)), len(set(cs_bin)), len(set(cs_xml)))
check("cSerialiseTweakVar is built by 5 game functions: 0x58fb60 (DebugPages), 0x8b4a10, 0xa08140, 0xa0a820, 0xa0aba0 (DynamicMixer); cSerialiseBIN by 6 and cSerialiseXML by 37",
      sorted(set(cs_tv)) == [0x58FB60, 0x8B4A10, 0xA08140, 0xA0A820, 0xA0ABA0] and len(set(cs_bin)) == 6 and len(set(cs_xml)) == 37,
      [len(set(cs_tv)), len(set(cs_bin)), len(set(cs_xml))])
st = {}
for r in list(csv.reader(open(os.path.join(ROOT, "analysis/strings.tsv")), delimiter="\t"))[1:]:
    if len(r) == 3:
        st.setdefault(r[1], set()).update(int(x, 16) for x in r[2].split(",") if x)
check("0x58fb60 uses the strings DebugPages, Visible, CurrentPage, ActiveList: the debug-page manager state goes through the TweakVar serialiser",
      all(0x58FB60 in st.get(x, ()) for x in ("DebugPages", "Visible", "CurrentPage", "ActiveList\\\\")))
kids = [k for k, v in hier.items() if "TweakSystem@NServer" in v.split(",")]
check("19 RTTI classes derive (directly) from NServer::TweakSystem, among them the Catnip/LiveUpdate, Lighting, LensFlare, Iclepart, audio and Tripod camera managers",
      len(kids) == 19 and {"cCameraDataManager@Tripod", "cCameraDirector@Cameras", "cReloadTweakSystem@LiveUpdateReload", "PhysicsEntitiesCatnip@LiveUpdate",
                           "cLightingTweakServer@Lighting", "cLensFlareTweakServer@LensFlare", "cIclepartsTweakSystem@Icleparts_Game", "BlimeyTweakSystem@TweakVar"} <= set(kids), len(kids))
check("NServer::TweakInterface has one derived class only: NServer::NullTweakInterface (no network implementation in the exe)",
      [k for k, v in hier.items() if "TweakInterface@NServer" in v.split(",")] == ["NullTweakInterface@NServer"])
disp = fn(0x41D2C0)
check("the null interface dispatches in-process: 0x41d2c0 walks the system list (0x41dd80), compares the path against each system's prefix (+4) with 0x530a10, then calls system slot +0x1c",
      "call 0x41dd80" in disp and "call 0x530a10" in disp and "mov edx, dword ptr [edx + 0x1c]" in disp and "mov edi, dword ptr [edx + 4]" in disp)


pfx = {0x851DB0: (0xD41EE4, "Catnip/Lighting/"), 0x84ADF0: (0xD41E5C, "Catnip/LensFlare/")}
check("a tweak system's path prefix is a .data pointer copied to this+4 by its constructor: cLightingTweakServer 0x851db0 -> 'Catnip/Lighting/', cLensFlareTweakServer 0x84adf0 -> 'Catnip/LensFlare/'",
      all(fn(c)[2:4] == [f"mov ecx, dword ptr [{g:#x}]", "mov dword ptr [eax + 4], ecx"] and cstr(u32(g)) == p_ for c, (g, p_) in pfx.items()), "")
h = fn(0x851E00)
check("the Lighting handler 0x851e00 matches the incoming path against that prefix (strncmp-like 0x530a10, length cached at 0xd8cd28 by the initializer 0xb86fe0) before reading the rest",
      h[2:4] == ["mov esi, dword ptr [esp + 0xc]", "push edi"] and "call 0x530a10" in h and h.count("mov eax, dword ptr [0xd8cd28]") == 1
      and text(0xB86FE0, 0x20)[:3] == ["mov eax, dword ptr [0xd41ee4]", "lea edx, [eax + 1]", "mov cl, byte ptr [eax]"])
sect = SECS[".data"]
check("`Cheats/qa_menus`: bool tweak registered by the static initializer 0xb82f40 on the global 0xd8b058, which lies past the file-backed part of .data (bss, zero at load)",
      text(0xB82F40, 0x18)[:3] == ["push 0xd8b058", "push 0xc1edb4", "call 0x487b40"] and cstr(0xC1EDB4) == "Cheats/qa_menus"
      and 0xD8B058 >= sect[0] + sect[2] and 0xD8B058 < sect[0] + sect[1], f".data raw end={sect[0] + sect[2]:#x}, virtual end={sect[0] + sect[1]:#x}")
uses = []
for m in re.finditer(re.escape(struct.pack("<I", 0xD8B058)), text_sec):
    a = 0x401000 + m.start()
    own = owner(a)
    ins_ = [x for x in dis(own, max(sizes[own], a - own + 16)) if x[0] + 1 <= a < x[0] + 8]
    uses.append((hex(own), a, ins_[-1][1] if ins_ else None))
print("   uses of the qa_menus global:", [(u[0], hex(u[1]), u[2]) for u in uses])
check("the qa_menus global is never written by code: 4 `cmp` in 0x78acc0, 0x78ad10, 0x7fc0d0, 0x7fc9b0 and one `push` (registration, 0xb82f45)",
      sorted((u[0], u[2]) for u in uses if not 0xB79000 <= u[1] < 0xB90000) == [("0x78acc0", "cmp"), ("0x78ad10", "cmp"), ("0x7fc0d0", "cmp"), ("0x7fc9b0", "cmp")]
      and [(hex(u[1]), u[2]) for u in uses if 0xB79000 <= u[1] < 0xB90000] == [("0xb82f41", "push")], uses)
DM = ["Exit Debug Menu", "Reset Interactive Bodies", "Select Light Rig", "Render Environment Collision", "Select Vehicle", "PowerPlay Debug Rendering", "Select PowerPlay",
      "Power Cheat", "Track Walker", "Car to Car Collisions", "Immune To Area Of Effect", "Force Finish on Next Line Cross", "Force All Humans To Finish", "Select Trigger", "Debug Menu"]
dm_fns = {0x7FC0D0, 0x7FC160, 0x7FC5D0}
check("InGameUI::cDebugMenu items: 15 labels referenced by the menu builders 0x7fc0d0 / 0x7fc160 / 0x7fc5d0",
      all(st.get(x, set()) & dm_fns for x in DM) and rtti[".?AVcDebugMenu@InGameUI@@"] == 0xC1EBE4 and len(vt_slots(0xC1EBE4, 16)) == 16, "")
gs = text(0x412FC0, 1054)
i_dev = gs.index("push 0xba2e38")
gsn = sorted(k for k, v in st.items() if k.startswith("game_setup/") and 0x412FC0 in v)
check("`game_setup/use_dev_menus` is a member (this+0x1078) of the game-setup object built by 0x412fc0, preset to 0 just before registration; the constructor registers 37 'game_setup/' names",
      gs[i_dev - 2:i_dev + 3] == ["lea edi, [esi + 0x1078]", "push edi", "push 0xba2e38", "mov byte ptr [edi], 0", "call 0x487b40"] and len(gsn) == 37, f"names={len(gsn)}")

ld = vt_slots(rtti[".?AVLoader@NServer@@"], 12)
okl = []
for f_, offs in zip(ld[6:12], ({0x1C, 0x14}, {0x1C, 0x14}, {0x28, 0x20}, {0x28, 0x20}, {0x40}, {0x2C})):
    t = fn(f_)
    got = {int(m.group(1), 16) for x in t for m in [re.match(r"mov edx, dword ptr \[edx \+ (0x[0-9a-f]+)\]$", x)] if m}
    okl.append("call 0x41dd80" in t and "call 0x530a10" in t and got == offs)
check("NServer::Loader slots 6..11 (the parser callbacks): each walks the TweakSystem list (0x41dd80), compares prefixes (0x530a10) and forwards to a typed TweakSystem slot (+0x1c/+0x14, +0x1c/+0x14, +0x28/+0x20, +0x28/+0x20, +0x40, +0x2c)",
      all(okl) and ld[0] == 0x41D270, okl)
check("143 functions construct an NServer::Loader (0x41d180) in calls.tsv: the Loader is the common entry of the game's .params consumers", len(ec[0x41D180]) == 143, len(ec[0x41D180]))

# ---------------------------------------------------------------- F. defaults and what ships
dflt = collections.Counter()
true_names = []
for t_ in (0x487B40, 0x487AE0, 0x487A20):
    for a in sites[t_]:
        if static(a) and text_sec[a - 5 - 0x401000] == 0x68 and text_sec[a - 10 - 0x401000] == 0x68:
            g = struct.unpack_from("<I", text_sec, a - 9 - 0x401000)[0]
            where = "file" if g < SECS[".data"][0] + SECS[".data"][2] else "bss"
            dflt[(ALL[t_], where)] += 1
            if t_ == 0x487B40 and where == "file" and exe[off(g)]:
                true_names.append(cstr(struct.unpack_from("<I", text_sec, a - 4 - 0x401000)[0]))
print("   static variables by initial storage:", dict(dflt), " bool file-backed true:", len(true_names))
check("static bool/float/int tweak variables: 512 float / 197 bool / 72 int start from file-backed .data, 118 float / 305 bool / 11 int are in bss (zero at load); 188 of the 197 file-backed bools are true",
      dflt == {("float", "file"): 512, ("bool", "bss"): 305, ("bool", "file"): 197, ("float", "bss"): 118, ("int", "file"): 72, ("int", "bss"): 11} and len(true_names) == 188, dict(dflt))
check("`game_setup/enable_TrackTivity` is preset to true in the file (0xd11338 = 1) while `Cheats/qa_menus`, `NetTemp/FixTickRate` and `TrackTivity/Replay/Force Num Ticks from Replay Inputs` are in bss",
      "game_setup/enable_TrackTivity" in true_names and exe[off(0xD11338)] == 1 and all(g >= 0xD65000 for g in (0xD8B058, 0xD66B38, 0xD71238)))
seg = [x for x in text(0x79AC6F, 0x70) if x]
j = seg.index("call 0x7fbef0")
check("the debug menu object is built unconditionally in the in-game UI initializer 0x79aa70 (one branch only: allocation failure), from the gfx named at 0xbac870",
      sum(1 for x in seg[:j] if x.startswith("j")) == 1 and seg[j - 1] == "mov ecx, eax" and cstr(0xBAC870) == "Resident|UI\\InGame\\DebugMenu.gfx", seg[:3])
from common import hash_path
shipped = [os.path.exists(os.path.join(ROOT, "out/resident/ui", p)) for p in ("ingame/debugmenu.gfx", "hud/debughud.gfx")]
check("debugmenu.gfx and debughud.gfx are extracted from the archives under out/resident/ui, and hash_path of their paths is 0xc08070e0 / 0x4481c482",
      all(shipped) and hash_path("ui/ingame/debugmenu.gfx") == 0xC08070E0 and hash_path("ui/hud/debughud.gfx") == 0x4481C482, shipped)

crlf = sum(1 for p in files if b"\r\n" in open(p, "rb").read() and b"\n" not in open(p, "rb").read().replace(b"\r\n", b""))
check("all .params files use CRLF line ends only", crlf == len(files), f"{crlf}/{len(files)}")
check("the registry's TweakSystem (Blimey) has a null path prefix (this+4 = 0): a system without prefix receives every path",
      "mov dword ptr [eax + 4], 0" in ctor and any("test edi, edi" == x for x in fn(0x41D2C0)))
helpers = [k for k, v in hier.items() if k.startswith("?$cTweakableClassHelper") and v == "cTweakableBase@TweakVar"]
check("32 instantiations of TweakVar::cTweakableClassHelper<T> derive from cTweakableBase (31 GameLogicNew classes + InGame::cInGameResources)",
      len(helpers) == 32, len(helpers))

# ---------------------------------------------------------------- G. figures quoted in the chapter
check("the registry of vehicle settings 0x8df100 holds 31 float registrations and no other registration kind (docs/19 A.1: 30 settings + Mass)",
      {ALL[t_]: sum(1 for a in v if 0x8DF100 <= a < 0x8DF100 + sizes[0x8DF100]) for t_, v in sites.items() if any(0x8DF100 <= a < 0x8DF100 + sizes[0x8DF100] for a in v)} == {"float": 31})
check("literal names: the 10 largest top-level groups (ties in any order)", set(pre.most_common(10)) == {("Audio", 311), ("Vehicles", 208), ("RaceSetup", 204), ("UI", 151), ("Physics", 137),
                                                                                         ("Lighting", 131), ("CameraDirector", 131), ("Rumble", 112), ("SSAI", 109), ("Particles", 95)}, pre.most_common(10))
check("328 literal names carry an 'NN;' order prefix; RaceSetup/Scoring has 131 literal names",
      sum(1 for n in nm_s | nm_d if re.search(r"/\d+[a-z]?;", n)) == 328 and sum(1 for n in nm_s | nm_d if n.startswith("RaceSetup/Scoring/")) == 131)
check("assignments and value kinds of the chapter: 390 935 assignments; float 243 981, bool 84 052, quoted 24 912, int 13 194, empty 10 248, bare 9 669, array 4 879; 845 distinct bare words",
      len(rows) == 390935 and dict(vkinds) == {"float": 243981, "bool": 84052, "quoted": 24912, "int": 13194, "empty": 10248, "bare": 9669, "array": 4879} and len(bare) == 845, len(rows))
check("punctuation counts: 254 545 range brackets, 4 879 array brackets; matched lines 5 485 in 164 files, 385 names",
      punct == collections.Counter({"(": 254545, ")": 254545, ",": 254545, "[": 4879, "]": 4879}) and (len(hit), len({r[0] for r in hit}), len(hit_names)) == (5485, 164, 385))
check("matched names by top-level group: RaceSetup 201, RaceSetupOverlay 26, CameraDirector 26, EnvironmentSS 22, PlayerLOD 19, UI 15, RaceSetupStatic 14",
      all(tops[k] == v for k, v in {"RaceSetup": 201, "RaceSetupOverlay": 26, "CameraDirector": 26, "EnvironmentSS": 22, "PlayerLOD": 19, "UI": 15, "RaceSetupStatic": 14}.items()))
check("unmatched lines: CameraDirector 71 720, PostProcessDatabase 68 808, Vehicles 62 744, Cameras 58 361, Powerplays 40 514",
      [(k, un[k]) for k in ("CameraDirector", "PostProcessDatabase", "Vehicles", "Cameras", "Powerplays")] == [("CameraDirector", 71720), ("PostProcessDatabase", 68808),
                                                                                                     ("Vehicles", 62744), ("Cameras", 58361), ("Powerplays", 40514)])
check("range comparison of the chapter: 3 544 lines, 3 443 equal, 201 names, 8 differing names", (len(rl), len(same), len({x[0] for x in rl}), len(diff)) == (3544, 3443, 201, 8))
ld_par = hier["Loader@NServer"].split(",")
check("NServer::Loader derives from NFile::Loader; the exe has exactly 4 NServer classes (Loader, TweakInterface, NullTweakInterface, TweakSystem)",
      "Loader@NFile" in ld_par and sorted(k for k in rtti if k.endswith("@NServer@@")) == sorted(".?AV" + x + "@NServer@@" for x in ("Loader", "NullTweakInterface", "TweakInterface", "TweakSystem")))
check("0x7daae0 (RigidBodies.params) and 0x79e730 (GameplayParameters.params) are among the constructors of the NServer::Loader",
      {0x7DAAE0, 0x79E730} <= ec[0x41D180] and 0x7DAAE0 in st.get("Resident(noassert)|Generic/Params/RigidBodies.params", ()) and 0x79E730 in st.get("Resident(noassert)|GameLogic/GameplayParameters.params", ()))
check("the six Loader callbacks each build a NullTweakInterface (vtable 0xba494c) on the stack before dispatching",
      all(any(x.startswith("mov dword ptr [esp + ") and x.endswith("], 0xba494c") for x in fn(f_)) for f_ in vt_slots(rtti[".?AVLoader@NServer@@"], 12)[6:12]))
check("LiveUpdateReload::cReloadCommandTyped has 3 specializations (ColorCubeManager, EnvironmentPhysicsManager, Skydome); four 'Reload …' labels are referenced by code",
      len([k for k in rtti if "cReloadCommandTyped" in k]) == 3 and all(st.get(x) for x in ("Reload Skydome", "Reload Color Cubes", "Reload Track Collision Data", "Reload Track Language Collision Data")))
check("Catnip prefixes exist as strings: Audio/Trigger, Audio/Portal, Audio/SwooshBox, PowerplayTimelines, Physics/InteractiveObjects",
      all(("Catnip/" + x).encode() + b"\0" in exe for x in ("Audio/Trigger/", "Audio/Portal/", "Audio/SwooshBox/", "PowerplayTimelines/", "Physics/InteractiveObjects/")))
check("debug action and label counts: 41 DebugCheat_ strings, 10 PCcheat; labels, 13 QA/, 23 debug/, 13 TrackTivity/, 50 Profiler/, 62 DebugPages/, 12 Squeezer/",
      sum(1 for k in st if k.startswith("DebugCheat_")) == 41 and sum(1 for k in st if k.startswith("PCcheat;")) == 10
      and all(len([n for n in nm_s | nm_d if n.startswith(p)]) == c for p, c in (("QA/", 13), ("debug/", 23), ("TrackTivity/", 13), ("Profiler/", 50), ("DebugPages/", 62), ("Squeezer/", 12))))
dm = text(0x7FC0D0, 135)
i_q = dm.index("cmp byte ptr [0xd8b058], 0")
check("0x7fc0d0: if qa_menus is non-zero the six developer entries (Select PowerPlay ... Reset Interactive Bodies) are skipped; 'QA Cheats' and 'Exit Debug Menu' are always added",
      dm[i_q + 2:i_q + 3] == ["mov ecx, esi"] and dm[i_q + 3] == "jne 0x7fc13d"
      and [cstr(int(x.split()[1], 16)) for x in dm if x.startswith("push 0xc1ec") or x.startswith("push 0xbbb444")]
      == ["Select PowerPlay", "PowerPlay Debug Rendering", "Select Vehicle", "Render Environment Collision", "Select Light Rig", "Reset Interactive Bodies", "QA Cheats", "Exit Debug Menu"]
      and cstr(0xBBB444) == "QA Cheats")
check("the debug menu constructor 0x7fbef0 has one static caller (0x79aa70); its page builder 0x7fc0d0 has none (reached through the object)",
      ec[0x7FBEF0] == {0x79AA70} and ec[0x7FC0D0] == set())
check("NetTemp/TickRateMax starts at 10 in the file (0xd199d8)", u32(0xD199D8) == 10)
done()
