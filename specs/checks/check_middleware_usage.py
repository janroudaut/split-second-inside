"""SPEC mw-2: linked versus reached, one method for every library (docs/22, docs/review/14-middleware.md).

One reachability closure over analysis/functions.tsv and the rel32/vtable/data scan of the exe, three nested bounds:
  L  direct calls and tail jumps from the system roots (state vtables, WinMain chain, init, audio thread)
  M  L plus every vtable stored by a reached function and every function address used as an immediate
  H  M plus data tables: any .rdata/.data address used as an immediate pulls in the 32 words after it that are function starts
and a separate "no reference" class (no call, no tail jump, no immediate, no data word, so not even a vtable slot).
The .text is split into disjoint zones; the limits of each zone are inferences, checked here against labels (vtable slots,
ctor stores, strings, Ghidra FID names).
"""
import bisect
import collections
import csv
import re
import struct

import capstone
import pefile
from common import GAME, ROOT, check, done

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
pe = pefile.PE(EXE)
TL, TS = 0x401000, 0x799F91
text = exe[0x1000:0x1000 + TS]
RD, DT = (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0xA793C)

rows = list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:]
fns = sorted((int(r[0], 16), int(r[2]), r[1]) for r in rows)
starts = [f[0] for f in fns]
size = {f[0]: f[1] for f in fns}
fname = {f[0]: f[2] for f in fns}
fset = set(starts)
b = lambda s: sum(size[f] for f in s)


def owner(a):
    i = bisect.bisect_right(starts, a) - 1
    return starts[i] if i >= 0 and a < starts[i] + max(size[starts[i]], 1) else None


def w32(va):
    for base, off, n in (RD, DT):
        if base <= va < base + n - 3:
            return struct.unpack_from("<I", exe, off + va - base)[0]
    return None


def cstr(va):
    off = RD[1] + va - RD[0]
    return exe[off:exe.index(b"\0", off)].decode("latin1")


RTTI = [l.split() for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")]
vtaddr = collections.defaultdict(list)
for r in RTTI:
    n = r[0]
    vtaddr[int(r[3], 16)].append(n[4:-2] if n.endswith("@@") else n[4:])


def vtable(va):
    out = []
    while True:
        x = w32(va + 4 * len(out))
        if x is None or not TL <= x < 0xB9B000:
            return out
        out.append(x)


slotsof = {v: vtable(v) for v in vtaddr}


def family(n):
    if n.startswith("hk") or n.startswith("?$hk"):
        return "havok"
    if n[:3] in ("GFx", "GAS") or (n[0] == "G" and n[1:2].isupper() and "@" not in n):
        return "scaleform"
    if "@Quazal" in n:
        return "quazal"
    return "game"


# --- scans -------------------------------------------------------------------------------------------------------
def owner_ext(a):
    """Strict owner, or the preceding function when the gap before the next function is at most 4 KiB (function tails)."""
    i = bisect.bisect_right(starts, a) - 1
    if i < 0:
        return None
    end = starts[i] + max(size[starts[i]], 1)
    nxt = starts[i + 1] if i + 1 < len(starts) else end
    return starts[i] if a < (nxt if nxt - end <= 4096 else end) else None


class Graph:
    def __init__(self, own):
        self.vstore = collections.defaultdict(set)
        self.imm = collections.defaultdict(set)
        self.imm_data = collections.defaultdict(set)
        self.callers = collections.defaultdict(set)
        self.callees = collections.defaultdict(set)
        for i in range(len(text) - 3):
            x = struct.unpack_from("<I", text, i)[0]
            if x in vtaddr or x in fset or RD[0] <= x < DT[0] + DT[2]:
                o = own(TL + i)
                if o is not None:
                    if x in vtaddr:
                        self.vstore[o].add(x)
                    if x in fset and x != o:
                        self.imm[o].add(x)
                    if RD[0] <= x < DT[0] + DT[2]:
                        self.imm_data[o].add(x)
            if text[i] in (0xE8, 0xE9) and i < len(text) - 4:
                t = (TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0]) & 0xFFFFFFFF
                if t in fset:
                    o = own(TL + i)
                    if o is not None:
                        self.callers[t].add(o)
                        self.callees[o].add(t)


G, GE = Graph(owner), Graph(owner_ext)
vstore, imm, imm_data, callers, callees = G.vstore, G.imm, G.imm_data, G.callers, G.callees
dword = collections.defaultdict(set)
for base, off, n in (RD, DT):
    for i in range(0, n - 3, 4):
        x = struct.unpack_from("<I", exe, off + i)[0]
        if x in fset:
            dword[x].add(base + i)
imm_in = collections.defaultdict(set)
for o, xs in imm.items():
    for x in xs:
        imm_in[x].add(o)

rt = {ns[0]: v for v, ns in vtaddr.items()}
roots = [0x401160, 0x402860, 0x410BD0, 0x402ED0, 0x558760, 0x4011C0, 0xA172B0, 0xB662D0, 0x7EC9B0, 0xA13880, 0xA13120, 0xA13200, 0xA18020]
for k, v in rt.items():
    if k.endswith("State@GameStates"):
        roots += slotsof[v]
roots += slotsof[rt["cSystem@Init"]]
roots = [r for r in roots if r in fset]


def table(x):
    return [w for k in range(32) if (w := w32(x + 4 * k)) in fset]


def closure(mode, only_vt=None, g=G):
    callees, imm, vstore, imm_data = g.callees, g.imm, g.vstore, g.imm_data
    seen, q = set(), list(roots)
    while q:
        u = q.pop()
        if u in seen:
            continue
        seen.add(u)
        nx = set(callees[u])
        if mode >= 1:
            nx |= imm[u]
            for v in vstore.get(u, ()):
                if only_vt is None or v in only_vt:
                    nx |= set(slotsof[v])
        if mode >= 2:
            for x in imm_data[u]:
                nx |= set(table(x))
        q += [v for v in nx if v in fset and v not in seen]
    return seen


S = [closure(m) for m in (0, 1, 2)]
SE = [closure(m, g=GE) for m in (0, 1, 2)]
check("closure sizes: L 7,867, M 17,730, H 28,438 of 45,679 functions; nested L <= M <= H", [len(s) for s in S] == [7867, 17730, 28438] and S[0] <= S[1] <= S[2], [len(s) for s in S])
check("whole executable: L reaches 17.2 %, M 38.8 % (docs/review/10-interface.md quotes 38 %), H 62.3 % of the functions", [round(100 * len(x) / len(fns), 1) for x in S] == [17.2, 38.8, 62.3])

# --- zones -------------------------------------------------------------------------------------------------------
ZL = [(0x5DC90E, 0x5DFBD0), (0x5E5734, 0x5E8100)]
LIBZ = [("Havok 5.5", [(0x5F3FB0, 0x755D54), (0xB0A8D0, 0xB18792)]), ("Quazal core", [(0x590000, 0x5F3FB0)]), ("Quazal RV", [(0xAF0000, 0xB0A8D0)]),
        ("Scaleform GFx", [(0x8E6CE0, 0x9F2810)]), ("CRT", [(0x755DFD, 0x771300)]), ("Studio net layer", [(0x870000, 0x889000), (0x9FD000, 0xA36000)])]


def lib_of(f):
    if f >= 0x118E000:
        return "SecuROM stub"
    if fname[f].startswith("Unwind@"):
        return "SEH funclets"
    if size[f] == 6 and text[f - TL:f - TL + 2] == b"\xff\x25":
        return "import thunks"
    if any(a <= f < z for a, z in ZL):
        return "zlib"
    for name, rs in LIBZ:
        if any(a <= f < z for a, z in rs):
            return name
    return "game+rest"


L = {f: lib_of(f) for f in starts}
LIBS = ["SecuROM stub", "Havok 5.5", "Quazal core", "Quazal RV", "zlib", "Scaleform GFx", "CRT", "Studio net layer", "import thunks", "SEH funclets", "game+rest"]
by = {l: [f for f in starts if L[f] == l] for l in LIBS}
check("the eleven zones partition the 45,679 functions (disjoint by construction)", sum(len(v) for v in by.values()) == len(fns) == 45679)
intext = [f for f in starts if f < 0x118E000]
unlisted = TS - b(intext)
gaps = [(f + size[f], n) for f, n in zip(intext, intext[1:] + [TL + TS]) if n > f + size[f]]
pad = sum(1 for a, n in gaps for x in text[a - TL:n - TL] if x in (0xCC, 0x90, 0))
check("17 functions lie in the .secu section (protection stub, outside .text); the 45,662 others sum to 7,177,918 bytes (3,153 of them overlap the next function), leaving 795,940 of the 7,970,705 bytes of .text outside any listed function (792,787 net): 392,751 are padding (int3, nop, zero) and 403,189 other content (function tails missing from the export, jump tables, data in code)",
      (len(starts) - len(intext), b(intext), unlisted, sum(n - a for a, n in gaps), pad) == (17, 7177918, 792787, 795940, 392751), (len(starts) - len(intext), b(intext), unlisted, pad))

gz = {r[1]: r[2] for r in (l.rstrip("\n").split("\t") for l in open(ROOT + "/analysis/strings.tsv")) if len(r) > 2}
# labels used to validate the limits
lab = collections.defaultdict(set)
for v, ns in vtaddr.items():
    for s in slotsof[v]:
        lab[s].add(family(ns[0]))
for o, vs in vstore.items():
    for v in vs:
        lab[o].add(family(vtaddr[v][0]))
only = lambda fam: sorted(f for f, s in lab.items() if s == {fam})
sc, qz = only("scaleform"), only("quazal")
inzone = lambda fs, z: [f for f in fs if any(a <= f < e for a, e in z)]
out_ = [f for f in sc if not any(x <= f < y for x, y in LIBZ[3][1])]
check("Scaleform zone [0x8e6ce0, 0x9f2810): 1,171 of the 1,192 functions that are slots or ctor stores of G*/GFx*/GAS* classes only lie inside; the other 21 are strays (6 in the game's AppGfx block 0x5329f0-0x53a000, the rest small shared stubs or game ctors, each under 200 bytes); first named function 0x8e6ce0 is `Wait`, then `TryAcquireCommit`",
      (len(sc), len(sc) - len(out_)) == (1192, 1171) and sum(0x5329F0 <= f < 0x53A000 for f in out_) == 6 and max(size.get(f, 0) for f in out_) < 200 and fname[0x8E6CE0] == "Wait" and fname[0x8E6DC0] == "TryAcquireCommit", (len(sc), len(out_)))
check("zone limits by strings: the vehicle code 'GameLogicDrifingState' (0x8e5130) ends below 0x8e6ce0, the GFx message 'IMM32.DLL is not available' (0x9f23f0) is inside, the game's TrackTivity serialiser string (0x9f71b0) is above 0x9f2810",
      gz["GameLogicDrifingState"] == "008e5130" and gz["Error: IMM32.DLL is not available, error code = 0x%X\\n"] == "009f23f0"
      and gz['<<<type="TrackTivity", "%s"'] == "009f71b0")
core = [f for f in qz if 0x580000 <= f < 0x5F3FB0]
check("Quazal core zone starts at the first Quazal-only vtable function 0x591550 and the last is 0x5f3ed0 (MD5KeyDerivation), 0x5f3fb0 being the first Havok store", (min(core), max(core)) == (0x591550, 0x5F3ED0), (hex(min(core)), hex(max(core))))
rv = [f for f in qz if 0xAF0000 <= f < 0xB0A8D0]
check("Quazal RV zone: first Quazal-only function 0xaf5560, last 0xb0a800, directly below the second Havok block (0xb0a8d0)", (min(rv), max(rv)) == (0xAF5560, 0xB0A800), (hex(min(rv)), hex(max(rv))))
zstr = {"deflate 1.2.3": 0xBDE098, "inflate 1.2.3": 0xBE1930, "incorrect header check": 0xD280AC, "stream error": 0xD28530, "buffer error": 0xD28560, "invalid distance too far back": 0xD28590}
check("zlib 1.2.3 is present: copyright strings ' deflate 1.2.3' and ' inflate 1.2.3' and the inflate/deflate error messages",
      all(cstr(a).strip().startswith(k) for k, a in zstr.items()), {k: cstr(a)[:20] for k, a in zstr.items()})
refs = {0x5DE580: "incorrect header check", 0x5DC990: "stream error", 0x5E7750: "invalid distance too far back"}
check("the functions that reference the zlib messages (0x5dc990, 0x5de580, 0x5e7750) all lie in the two zlib zones", all(any(a <= f < e for a, e in ZL) for f in refs))
check("zlib zones hold 43 functions, 21,554 bytes, bounded by Quazal functions on both sides (BerkeleySocket 0x5dc890 / CompressionAlgorithm 0x5dfbd0; HMACChecksum 0x5e5710 / PacketIn 0x5e8100)",
      (len(by["zlib"]), b(by["zlib"])) == (43, 21554) and 0x5DC890 in qz and 0x5DFBD0 in qz and 0x5E5710 in qz and 0x5E8100 in qz)
zent = {(c) for f in by["zlib"] for c in callers[f] | imm_in[f] if L[c] != "zlib"}
check("zlib has 8 entry functions, all called from Quazal's ZLibCompression (0x5d3bf0, 0x5d3e10, 0x5d3f80, 0x5d4020): Quazal bundles zlib, the game does not call it",
      zent == {0x5D3BF0, 0x5D3E10, 0x5D3F80, 0x5D4020} and all(L[c] == "Quazal core" for c in zent), sorted(hex(c) for c in zent))
gfxz = [k for k in gz if "zlib is not linked" in k or "libjpeg not included" in k or "jpeg system is not installed" in k.lower()]
check("Scaleform GFx was built without its own zlib and JPEG support: 'zlib is not linked' / 'libjpeg not included' messages exist and are referenced from the Scaleform zone",
      len(gfxz) == 5 and all(0x8E6CE0 <= int(x, 16) < 0x9F2810 for k in gfxz for x in gz[k].split(",")), len(gfxz))
check("Quazal selects zlib at start-up ('Network: set ZLib as compression engine' referenced by 0x5c30d0, a Quazal-zone function)",
      "Network: set ZLib as compression engine" in gz and gz["Network: set ZLib as compression engine"] == "005c30d0" and L[0x5C30D0] == "Quazal core")
crtn = [f for f in by["CRT"] if not fname[f].startswith(("FUN_", "thunk_FUN"))]
check("CRT zone [0x755dfd, 0x771300): 574 functions of which 363 carry a Ghidra name (FID matches) (__onexit, _atexit, _memset, _atol, __strdup, __mbschr...); the first game function is 0x772200 and the import thunks of ws2_32 resume at 0x77131e",
      len(by["CRT"]) == 574 and len(crtn) == 363 and fname[0x755F63] == "__onexit" and fname[0x771250] == "__mbschr_l" and fname[0x77131E] == "Ordinal_115", (len(by["CRT"]), len(crtn)))
check("Windows-only 'R60xx' runtime-error strings and 'Microsoft Visual C++ Runtime Library' are referenced by 0x75d6a4, inside the CRT zone",
      gz["Microsoft Visual C++ Runtime Library"] == "0075d6a4" and L[0x75D6A4] == "CRT")

# --- per-zone table ----------------------------------------------------------------------------------------------
ref_any = set()
for i in range(len(text) - 3):
    x = struct.unpack_from("<I", text, i)[0]
    if x in fset and owner_ext(TL + i) != x:
        ref_any.add(x)
    if text[i] in (0xE8, 0xE9) and i < len(text) - 4:
        t = (TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0]) & 0xFFFFFFFF
        if t in fset and owner_ext(TL + i) != t:
            ref_any.add(t)
noref = {f for f in starts if f not in ref_any and f not in dword}
tab = {}
tabe = {}
print("    %-18s %6s %9s | %6s %6s %6s | %6s %9s" % ("zone", "fn", "bytes", "L", "M", "H", "noref", "noref B"))
for l in LIBS:
    fs = set(by[l])
    tab[l] = (len(fs), b(fs), *[len(fs & s) for s in S], *[b(fs & s) for s in S], len(fs & noref), b(fs & noref))
    tabe[l] = (len(fs), b(fs), *[len(fs & s) for s in SE], *[b(fs & s) for s in SE])
    print("    %-18s %6d %9d | %6d %6d %6d | %6d %9d | ext %6d %6d %6d  bytes %8d %8d %8d" % (l, tab[l][0], tab[l][1], *tab[l][2:5], tab[l][8], tab[l][9], *tabe[l][2:5], *tabe[l][5:8]))
t = lambda l: tab[l]
te = lambda l: tabe[l]
check("Havok 5.5 (strict): 4,434 functions, 1,355,901 bytes; L 638 and M 2,037 equal bounds A and B of docs/12 (same closure); H 3,117; bytes L 136,757, M 666,615, H 947,354",
      t("Havok 5.5")[:8] == (4434, 1355901, 638, 2037, 3117, 136757, 666615, 947354))
check("Havok 5.5 (with function tails): L 831, M 2,496, H 3,526 (19 / 56 / 80 %); unreached at H 908 functions, 341,042 bytes (25 %)",
      te("Havok 5.5")[2:5] == (831, 2496, 3526) and len(by["Havok 5.5"]) - te("Havok 5.5")[4] == 908 and 1355901 - te("Havok 5.5")[7] == 341042)
check("Havok 5.5 no reference at all (raw scan of .text and data, function tails included): 451 functions, 161,262 bytes = 11.9 % of its bytes; 0.4 % for the game's own code",
      t("Havok 5.5")[8:] == (451, 161262) and round(100 * 161262 / 1355901, 1) == 11.9 and round(100 * t("game+rest")[9] / t("game+rest")[1], 1) == 0.4)
check("Scaleform GFx (refined zone): 4,569 functions, 1,047,937 bytes; strict L 341 (7 %), M 3,184 (70 %), H 4,289 (94 %); with tails 342 / 3,198 / 4,350; 34 functions (5,648 bytes) with no reference",
      t("Scaleform GFx")[:5] == (4569, 1047937, 341, 3184, 4289) and te("Scaleform GFx")[2:5] == (342, 3198, 4350) and t("Scaleform GFx")[8:] == (34, 5648))
Z = [f for f in starts if 0x8E0000 <= f < 0xA40000]
check("the old Scaleform zone 0x8e0000-0xa40000 (6,626 functions, 1.37 MB, docs/review/10) is too wide: 2,057 of its functions are vehicle, TrackTivity or network-layer code; strict closure reads 12 % / 70 % (ch. 10 quotes 12 % / 66 %)",
      len(Z) == 6626 and len(Z) - len(by["Scaleform GFx"]) == 2057 and round(100 * len(set(Z) & S[0]) / len(Z)) == 12 and round(100 * len(set(Z) & S[1]) / len(Z)) == 70,
      (len(set(Z) & S[1]) / len(Z)))
one = closure(1, set(rt.values()))
check("chapter 10 quotes 66 % for the old zone, this closure gives 70 %; restricting the closure to one vtable per class name (the `rt` dictionary of check_interface.py) gives 42 %, so that restriction alone does not explain the 4-point gap: cause not isolated",
      round(100 * len(set(Z) & one) / len(Z)) == 42 and "vt_by = {v: vtable(v) for v in rt.values()}" in open(ROOT + "/specs/checks/check_interface.py").read() and len(vtaddr) == 4552 and len(rt) == 2930, len(set(Z) & one) / len(Z))
check("Quazal core (NetZ, without zlib): 3,031 functions, 353,775 bytes; strict L 569, M 2,181, H 2,658, with tails 644 / 2,402 / 2,825; Quazal RV: 820 functions, 101,086 bytes; strict 62 / 587 / 740, with tails 77 / 690 / 753",
      t("Quazal core")[:5] == (3031, 353775, 569, 2181, 2658) and te("Quazal core")[2:5] == (644, 2402, 2825) and t("Quazal RV")[:5] == (820, 101086, 62, 587, 740) and te("Quazal RV")[2:5] == (77, 690, 753))
check("Studio net layer (cATVNetManager zone + Net/LiveWrapper zone): 2,397 functions, 313,772 bytes; strict L 612, M 1,418, H 2,221; with tails 641 / 1,837 / 2,257",
      t("Studio net layer")[:5] == (2397, 313772, 612, 1418, 2221) and te("Studio net layer")[2:5] == (641, 1837, 2257))
check("zlib: strict L reaches none, M 28 of 43, H all 43 (with tails L 13: some entry points hide in function tails)", t("zlib")[:5] == (43, 21554, 0, 28, 43) and te("zlib")[2:5] == (13, 28, 43))
check("CRT: 574 functions, 93,634 bytes; strict L 247, M 397, H 470; with tails 328 / 505 / 553; 11 without reference",
      t("CRT")[:5] == (574, 93634, 247, 397, 470) and te("CRT")[2:5] == (328, 505, 553) and t("CRT")[8] == 11)
check("SEH funclets (`Unwind@`): 12,445 functions, 139,979 bytes; strict L 0, M 20, H 859: they are entered through exception tables, not calls, so reachability does not apply",
      t("SEH funclets")[:5] == (12445, 139979, 0, 20, 859))
nf = [f for f in starts if L[f] not in ("SEH funclets", "SecuROM stub")]
check("without funclets and the protection stub: 33,217 functions, 7,037,939 bytes; strict reached L 7,864, M 17,707 (3,814,032 B), H 27,575; with tails L 8,919, M 22,822 (4,784,497 B), H 29,057",
      (len(nf), b(nf), len(set(nf) & S[0]), len(set(nf) & S[1]), b(set(nf) & S[1]), len(set(nf) & S[2]), len(set(nf) & SE[0]), len(set(nf) & SE[1]), b(set(nf) & SE[1]), len(set(nf) & SE[2]))
      == (33217, 7037939, 7864, 17707, 3814032, 27575, 8919, 22822, 4784497, 29057))
check("game+rest (studio code, STL instantiations, small libraries not separable): 17,224 functions, 3,749,530 bytes; strict L 5,309, M 7,768, H 13,922; with tails 5,955 / 11,555 / 14,625",
      t("game+rest")[:5] == (17224, 3749530, 5309, 7768, 13922) and te("game+rest")[2:5] == (5955, 11555, 14625))
check("third-party zones of .text: Havok 17.0 %, Scaleform 13.1 %, Quazal with zlib 6.0 %, C runtime 1.2 %, 37.3 % together",
      [round(100 * x / TS, 1) for x in (b(by["Havok 5.5"]), b(by["Scaleform GFx"]), b(by["Quazal core"]) + b(by["Quazal RV"]) + b(by["zlib"]), b(by["CRT"]), b(by["Havok 5.5"]) + b(by["Scaleform GFx"]) + b(by["Quazal core"]) + b(by["Quazal RV"]) + b(by["zlib"]) + b(by["CRT"]))] == [17.0, 13.1, 6.0, 1.2, 37.3])
check("588 functions (190,121 bytes) have no reference at all in the whole executable, 451 of them Havok", (len(noref), b(noref), len(set(by["Havok 5.5"]) & noref)) == (588, 190121, 451))
check("every zone obeys L <= M <= H in both graphs, and strict <= with tails", all(t(l)[2] <= t(l)[3] <= t(l)[4] and te(l)[2] <= te(l)[3] <= te(l)[4] and S[1] <= SE[1] and S[2] <= SE[2] for l in LIBS))
check("with tails the whole executable reaches L 19.5 %, M 50.0 %, H 70.1 % of the 45,679 functions", [round(100 * len(x) / len(fns), 1) for x in SE] == [19.5, 50.0, 70.1])
pie = [("Game code and unseparated rest", b(by["game+rest"])), ("Unlisted bytes (no function entry)", unlisted), ("Havok 5.5", b(by["Havok 5.5"])),
       ("Scaleform GFx", b(by["Scaleform GFx"])), ("Quazal core + RV + zlib", b(by["Quazal core"]) + b(by["Quazal RV"]) + b(by["zlib"])),
       ("Studio net layer", b(by["Studio net layer"])), ("SEH funclets", b(by["SEH funclets"])), ("CRT", b(by["CRT"])), ("Import thunks", b(by["import thunks"]))]
print("    pie:", pie)
check("the .text pie adds up to 7,970,705 bytes: 3,749,530 + 792,787 + 1,355,901 + 1,047,937 + 476,415 + 313,772 + 139,979 + 93,634 + 750",
      [x[1] for x in pie] == [3749530, 792787, 1355901, 1047937, 476415, 313772, 139979, 93634, 750] and sum(x[1] for x in pie) == TS, [x[1] for x in pie])

# --- imports ----------------------------------------------------------------------------------------------------
iat = {}
for e in pe.DIRECTORY_ENTRY_IMPORT:
    for im in e.imports:
        iat[im.address] = (e.dll.decode().lower(), im.name.decode() if im.name else "ord%d" % im.ordinal)
users = collections.defaultdict(set)
unl_users = collections.defaultdict(set)
for i in range(len(text) - 3):
    x = struct.unpack_from("<I", text, i)[0]
    if x in iat and (text[i - 2:i] in (b"\xff\x15", b"\xff\x25") or text[i - 1:i] == b"\xa1" or (text[i - 2:i - 1] == b"\x8b" and text[i - 1] & 0xC7 == 0x05)):
        o = owner_ext(TL + i)
        if o is not None:
            users[x].add(o)
        else:
            unl_users[x].add(TL + i)
ime = collections.defaultdict(set)
for _o, _xs in GE.imm.items():
    for _x in _xs:
        ime[_x].add(_o)
is_thunk = lambda o: size[o] == 6 and text[o - TL:o - TL + 2] == b"\xff\x25"


md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
thunk_sites = collections.defaultdict(set)
for i in range(len(text) - 4):
    if text[i] in (0xE8, 0xE9):
        t = (TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0]) & 0xFFFFFFFF
        if t in fset and is_thunk(t):
            thunk_sites[t].add(TL + i)
md.detail = True
thunk_imm = collections.defaultdict(set)
for i in range(len(text) - 3):
    x = struct.unpack_from("<I", text, i)[0]
    if x in fset and is_thunk(x):
        thunk_imm[x].add(TL + i)
_starts = {}
_fields = {}


def ext_end(o):
    end = o + max(size[o], 1)
    i = bisect.bisect_right(starts, o)
    nxt = starts[i] if i < len(starts) else end
    return nxt if nxt - end <= 4096 else end


def imm_fields(o):
    if o not in _fields:
        out = set()
        for x in md.disasm(text[o - TL:ext_end(o) - TL], o):
            if x.imm_offset:
                out.add(x.address + x.imm_offset)
            if x.disp_offset:
                out.add(x.address + x.disp_offset)
        _fields[o] = out
    return _fields[o]


def insn_starts(o):
    if o not in _starts:
        _starts[o] = {x.address for x in md.disasm(text[o - TL:ext_end(o) - TL], o)}
    return _starts[o]


def real_callers(t):
    return {owner_ext(s) for s in thunk_sites[t] if owner_ext(s) is not None and s in insn_starts(owner_ext(s))}


def eff(a):
    out = set()
    for o in users[a]:
        if is_thunk(o):
            out |= real_callers(o) | {owner_ext(s) for s in thunk_imm[o] if owner_ext(s) is not None and s in imm_fields(owner_ext(s))}
            out.add(o)
        else:
            out.add(o)
    return out


def unl_sites(a):
    out = set(unl_users[a])
    for o in users[a]:
        if is_thunk(o):
            out |= {x for x in thunk_sites[o] if owner_ext(x) is None}
    return out


imp = collections.defaultdict(lambda: [0, 0, 0, 0, 0, 0, 0])
for a, (d, n) in iat.items():
    u = eff(a)
    real = {x for x in u if not is_thunk(x)}
    r = imp[d]
    r[0] += 1
    ul = unl_sites(a)
    r[1] += bool(real or ul)
    r[6] += bool(ul and not real)
    for k in range(3):
        r[2 + k] += any(x in SE[k] for x in real) or (not real and any(x in SE[k] for x in u))
    r[5] += not real and not ul
for d, r in sorted(imp.items(), key=lambda t: -t[1][0]):
    print("    %-14s imports %3d  called %3d  L %3d  M %3d  H %3d  no caller %2d  only from unlisted code %2d" % (d, *r[:6], r[6]))
check("IAT: 17 DLLs, 330 imported functions (kernel32 124, user32 41, ws2_32 36, fmodex 66, fmod_event 26, binkw32 16, d3dx9_42 7, others 1-3)",
      len(imp) == 17 and sum(r[0] for r in imp.values()) == 330 and imp["kernel32.dll"][0] == 124 and imp["binkw32.dll"][0] == 16, (len(imp), sum(r[0] for r in imp.values())))
names = lambda d: sorted(n for a, (dd, n) in iat.items() if dd == d)
check("single-function DLLs: d3d9 = Direct3DCreate9, dinput8 = DirectInput8Create, xinput1_3 = ordinal 3 (XInputSetState), winmm = timeGetTime, wininet = InternetGetConnectedState, shlwapi = PathAppendA, gdi32 = GetStockObject",
      names("d3d9.dll") == ["Direct3DCreate9"] and names("dinput8.dll") == ["DirectInput8Create"] and names("xinput1_3.dll") == ["ord3"] and names("winmm.dll") == ["timeGetTime"]
      and names("wininet.dll") == ["InternetGetConnectedState"] and names("shlwapi.dll") == ["PathAppendA"] and names("gdi32.dll") == ["GetStockObject"])
check("d3dx9_42: 7 imports (3 texture creators, CompileShader, CompileShaderFromFileA, LoadSurfaceFromMemory...), no matrix, vector, mesh, font or sprite function; all 7 thunks sit at 0x755d54..0x755d78",
      len(names("d3dx9_42.dll")) == 7 and not any(re.search(r"Matrix|Vec|Mesh|Font|Sprite|Math|Quat", n) for n in names("d3dx9_42.dll")) and all(0x755D54 <= f <= 0x755D78 for f in starts if fname[f].startswith("D3DX")))
exports = {}
for d in ("binkw32.dll", "fmodex.dll", "fmod_event.dll"):
    exports[d] = len(pefile.PE(GAME + "/" + d).DIRECTORY_ENTRY_EXPORT.symbols)
check("exports of the shipped DLLs: binkw32 71, fmodex 693, fmod_event 421; imported 16 / 66 / 26 (22.5 %, 9.5 %, 6.2 %)",
      exports == {"binkw32.dll": 71, "fmodex.dll": 693, "fmod_event.dll": 421} and [round(100 * imp[d][0] / exports[d], 1) for d in exports] == [22.5, 9.5, 6.2], exports)
check("Bink: all 16 imports are called, all from game code (CMMBinkMovie, BinkLoad strings 0x57acd0, 0x57b720) and reached under M; no Bink function is called through a thunk-only path",
      imp["binkw32.dll"][:5] == [16, 16, 9, 16, 16] and imp["binkw32.dll"][5] == 0)
check("FMOD: 92 imports; reached L 74, M 92, H 92 once function tails are counted (strict M reached only 88: the hidden caller of registerDSP, 0x867248, sits in the tail of the 65-byte function 0x8671c0)",
      imp["fmodex.dll"][2:5] == [49, 66, 66] and imp["fmod_event.dll"][2:5] == [25, 26, 26] and owner_ext(0x867248) == 0x8671C0 and owner(0x867248) is None and size[0x8671C0] == 65, (imp["fmodex.dll"], imp["fmod_event.dll"]))
check("ws2_32: all 36 imports are called; gethostname, WSAAsyncSelect, listen and accept only from the tails of the Havok socket functions 0x6719b0 and 0x671b70 (hkBsdSocket, visual debugger), whose bodies the export cuts at 54 and 238 bytes",
      imp["ws2_32.dll"][:2] == [36, 36] and all(owner(x) is None and owner_ext(x) in (0x6719B0, 0x671B70) for x in (0x671AC1, 0x671C45, 0x671C92, 0x671E6D)) and (size[0x671B70], size[0x6719B0]) == (54, 238), imp["ws2_32.dll"])


def importers(dll):
    c = collections.defaultdict(set)
    for a, (d, n) in iat.items():
        if d == dll:
            for u in eff(a):
                if not is_thunk(u):
                    c[L[u]].add(n)
    return {k: len(v) for k, v in c.items()}


iw, ik = importers("ws2_32.dll"), importers("kernel32.dll")
check("ws2_32 importers: Quazal core 32 imports (BerkeleySocket), Havok 20 (hkBsdSocket, visual debugger), studio code 9; kernel32 importers: CRT 80, game 63, Scaleform 28, Havok 27, Quazal core 23, net layer 24",
      (iw.get("Quazal core"), iw.get("Havok 5.5"), iw.get("game+rest")) == (32, 20, 9) and (ik.get("CRT"), ik.get("game+rest"), ik.get("Scaleform GFx"), ik.get("Havok 5.5"), ik.get("Quazal core"), ik.get("Studio net layer")) == (80, 63, 28, 27, 23, 24), (iw, ik))
check("fmodex, fmod_event, binkw32, d3dx9_42, dinput8, xinput1_3, d3d9 and winmm are imported by game code only (no middleware zone touches them)",
      all(set(importers(d)) <= {"game+rest"} for d in ("fmodex.dll", "fmod_event.dll", "binkw32.dll", "d3dx9_42.dll", "dinput8.dll", "xinput1_3.dll", "d3d9.dll")) and set(importers("winmm.dll")) <= {"Quazal core", "Scaleform GFx"},
      {d: importers(d) for d in ("fmodex.dll", "binkw32.dll", "d3dx9_42.dll", "winmm.dll")})
addDSP = next(a for a, (d, n) in iat.items() if "addDSP@ChannelGroup" in n)
thunk = next(u for u in users[addDSP] if is_thunk(u))
ok_imm = {owner_ext(x) for x in thunk_imm[thunk] if owner_ext(x) is not None and x in imm_fields(owner_ext(x))}
check("the plain 4-byte scan lists Havok function 0x634340 as holding the address of the FMOD addDSP thunk (bytes inside an x87 sequence, no operand); decoding the owner rejects it, so every importer count above is instruction-validated",
      0x634340 in ime[thunk] and 0x634340 not in ok_imm, sorted(hex(c) for c in ime[thunk]))

hc = [a for a, (d, n) in iat.items() if n in ("HeapCreate", "HeapDestroy")]
check("the OEP 0x118f150 lies in .secu, so the CRT start-up chain is not a root: HeapCreate and HeapDestroy (called from 0x75e135, a CRT function) are the only 2 imports unreached at H",
      pe.OPTIONAL_HEADER.AddressOfEntryPoint + pe.OPTIONAL_HEADER.ImageBase == 0x118F150 and 0x118F150 >= 0x118E000
      and {o for a in hc for o in users[a]} == {0x75E135} and 0x75E135 not in SE[2] and sum(r[0] - r[4] for r in imp.values()) == 2, sum(r[0] - r[4] for r in imp.values()))
check("Havok licence strings: the Animation evaluation-key message is used by 0x6a5ff0 (reached by no bound), the Physics one by 0x6e29b0 (reached at M and H, not at L)",
      [v for k, v in gz.items() if k.startswith("Havok Animation evaluation key")] == ["006a5ff0"] and [v for k, v in gz.items() if k.startswith("Havok Physics evaluation key")] == ["006e29b0"] and
      0x6A5FF0 not in SE[2] and 0x6E29B0 in S[1] and 0x6E29B0 not in S[0] and L[0x6A5FF0] == L[0x6E29B0] == "Havok 5.5")

# --- the executable (docs/review/01-overview.md) ----------------------------------------------------------------
import datetime
secs = {x.Name.rstrip(b"\0").decode(): (x.Misc_VirtualSize, x.SizeOfRawData) for x in pe.sections}
check("PE32 x86 of 14,004,224 bytes: .text 7,970,705, .rdata 1,415,223, .data 686,396, .tls 6,161, .rsrc 4,123,316, .secu 19,088 bytes (virtual); raw sizes plus the 0x1000 header add up to the file",
      len(exe) == 14004224 and pe.FILE_HEADER.Machine == 0x14C and {k: v[0] for k, v in secs.items()} == {".text": 7970705, ".rdata": 1415223, ".data": 686396, ".tls": 6161, ".rsrc": 4123316, ".secu": 19088}
      and sum(v[1] for v in secs.values()) + pe.OPTIONAL_HEADER.SizeOfHeaders == 14004224, secs)
check("linker 8.0 and link time 2010-05-05 09:37:42 UTC (also locked by check_dating.py)",
      (pe.OPTIONAL_HEADER.MajorLinkerVersion, pe.OPTIONAL_HEADER.MinorLinkerVersion) == (8, 0) and datetime.datetime.fromtimestamp(pe.FILE_HEADER.TimeDateStamp, datetime.timezone.utc).strftime("%Y-%m-%d %H:%M:%S") == "2010-05-05 09:37:42")
rs = collections.Counter()
rn = collections.Counter()
for ty in pe.DIRECTORY_ENTRY_RESOURCE.entries:
    for r1 in ty.directory.entries:
        for r2 in r1.directory.entries:
            rs[pefile.RESOURCE_TYPE.get(ty.id, str(ty.id))] += r2.data.struct.Size
            rn[pefile.RESOURCE_TYPE.get(ty.id, str(ty.id))] += 1
check(".rsrc is 99 % icons: 110 RT_ICON images (4,089,008 bytes) in 11 icon groups, 11 resources of a custom type (25,674 bytes), one version block and one manifest",
      (rs["RT_ICON"], rn["RT_ICON"], rn["RT_GROUP_ICON"], rs["None"], rn["None"], rn["RT_VERSION"], rn["RT_MANIFEST"]) == (4089008, 110, 11, 25674, 11, 1, 1), (dict(rs), dict(rn)))
check("shares of .text and of the file used by chapter 1: .text is 56.9 % of the file; net layer 3.9 %, funclets 1.8 %, game and rest 47.0 %, outside any listed function 9.9 %",
      [round(100 * TS / 14004224, 1)] + [round(100 * x / TS, 1) for x in (b(by["Studio net layer"]), b(by["SEH funclets"]), b(by["game+rest"]), unlisted)] == [56.9, 3.9, 1.8, 47.0, 9.9])
check("the 17 DLLs of the import table: 3 middleware DLLs (fmodex, fmod_event, binkw32), 14 system DLLs; 330 functions, 92 + 16 middleware",
      len(imp) == 17 and imp["fmodex.dll"][0] + imp["fmod_event.dll"][0] == 92 and imp["binkw32.dll"][0] == 16)
exe_imp = sum(r[0] for r in imp.values())
used_M = sum(r[3] for r in imp.values())
print("    ", [hex(f) for f in out_]); print("    all imports", exe_imp, [sum(r[i] for r in imp.values()) for i in range(1, 6)])
# --- the first pie of docs/22 --------------------------------------------------------------------------------------
OLDQ = [(0x590000, 0x600000), (0x870000, 0x889000), (0x9FD000, 0xA36000), (0xAF0000, 0xB10000)]
inr = lambda f, rs: any(a <= f < z for a, z in rs)
oq = [f for f in starts if inr(f, OLDQ)]
q_h = [f for f in oq if inr(f, LIBZ[0][1])]
q_s = [f for f in oq if 0x8E0000 <= f < 0xA40000]
check("the four Quazal zones of docs/review/11 hold 6,640 functions / 855,740 bytes, but 348 functions (65,547 bytes) are Havok and 1,595 (218,231 bytes) lie inside the old Scaleform zone: the first pie counted 283,778 bytes twice",
      (len(oq), b(oq), len(q_h), b(q_h), len(q_s), b(q_s)) == (6640, 855740, 348, 65547, 1595, 218231), (len(oq), b(oq), len(q_h), b(q_h), len(q_s), b(q_s)))
check("the old pie remainder (4,384,918 bytes) (game, CRT and unlisted bytes) is 391,762 bytes below the new figures for game code, unlisted bytes, CRT, funclets and thunks (4,776,680): 283,778 bytes of double counting plus the vehicle, TrackTivity and net-layer code that the wide Scaleform zone swallowed", 4776680 - 4384918 == 391762 and b(by["game+rest"]) + unlisted + b(by["CRT"]) + b(by["SEH funclets"]) + b(by["import thunks"]) == 4776680)
done()
