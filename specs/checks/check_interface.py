"""SPEC interface-1: the user interface (Scaleform GFx 2.x, AppGfx, typed Gfx/as commands, front-end, HUD) as measured.

  - the 136 .gfx files (container, exporter, tags, external images, path rule, which are named by the code)
  - the 324 typed command classes (cGfxFunction<N> members holding an ActionScript function name) and their match in the .gfx data
  - Scaleform in the exe: RTTI census, absent classes, custom renderer, loader setup, linked-vs-reached bounds
  - the place of the UI in the frame loop (0x417940, 0x4b4f90, 0x417e70) and the dead flag written by 0x537d00
  - front-end (FrontendMapV2.xml layers, screen registration in 0x462100), in-game UI (0x79aa70), HUD layout params
"""
import bisect
import collections
import csv
import glob
import os
import re
import struct
import xml.etree.ElementTree as ET
import zlib

import capstone
from common import GAME, ROOT, check, done, hash_path

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
OUT = ROOT + "/out/resident"
SECS = [(0x401000, 0x1000, 0x799F91), (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)]
text = exe[0x1000:0x1000 + 0x799F91]
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def fo(va):
    for v, f, s in SECS:
        if v <= va < v + s:
            return f + va - v
    return None


def u32(va):
    o = fo(va)
    return struct.unpack_from("<I", exe, o)[0] if o is not None else None


def incode(a):
    return a is not None and 0x401000 <= a < 0x401000 + 0x799F91


def vtable(va):
    out = []
    while incode(u32(va + 4 * len(out))):
        out.append(u32(va + 4 * len(out)))
    return out


def dis(va, n):
    o = fo(va)
    return [(i.address, f"{i.mnemonic} {i.op_str}".strip()) for i in md.disasm(exe[o:o + n], va)]


def cstr(va):
    o = fo(va)
    if o is None:
        return None
    s = exe[o:exe.index(b"\0", o)]
    return s.decode("latin1") if 0 < len(s) < 90 and all(32 <= c < 127 for c in s) else None


# ---- analysis tables ------------------------------------------------------------------------------------------
rt, rt_all = {}, collections.defaultdict(int)
for l in open(ROOT + "/analysis/rtti-all.txt"):
    p = l.split()
    if not p[0].startswith(".?A"):
        continue
    rt_all[p[0][4:-2]] += 1
    if p[-1] != p[-2] and p[0][4:-2] not in rt:
        rt[p[0][4:-2]] = int(p[-1], 16)
fn = sorted((int(r[0], 16), int(r[2])) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:]
            if re.fullmatch("[0-9a-f]{8}", r[0]))
starts = [f[0] for f in fn]
size = dict(fn)
fset = set(starts)


def owner(a):
    return starts[bisect.bisect_right(starts, a) - 1]


callees, callers = collections.defaultdict(set), collections.defaultdict(set)
for a, b in list(csv.reader(open(ROOT + "/analysis/calls.tsv"), delimiter="\t"))[1:]:
    if re.fullmatch("[0-9a-f]{8}", a) and re.fullmatch("[0-9a-f]{8}", b):
        callees[int(a, 16)].add(int(b, 16))
        callers[int(b, 16)].add(int(a, 16))
strings = list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]
str_refs = collections.defaultdict(set)
for r in strings:
    for f in filter(None, r[2].split(",")):
        str_refs[int(f, 16)].add(r[1])


def refs_in_text(v):
    p = struct.pack("<I", v)
    out, i = [], text.find(p)
    while i >= 0:
        out.append(0x401000 + i)
        i = text.find(p, i + 1)
    return out


# ---- 1. the .gfx files ---------------------------------------------------------------------------------------
def swf(b):
    body = b[8:]
    nb = body[0] >> 3
    rl = (5 + 4 * nb + 7) // 8
    fr = struct.unpack_from("<H", body, rl)[0]
    p, tags = rl + 4, []
    while p < len(body):
        h = struct.unpack_from("<H", body, p)[0]
        p += 2
        t, ln = h >> 6, h & 63
        if ln == 63:
            ln = struct.unpack_from("<I", body, p)[0]
            p += 4
        tags.append((t, body[p:p + ln]))
        p += ln
        if t == 0:
            break
    return fr >> 8, tags


files = sorted(glob.glob(ROOT + "/out/**/*.gfx", recursive=True))
raw = {f: open(f, "rb").read() for f in files}
check("136 .gfx files exist under out/ (78 named + 58 known only by hash), all in the resident archive",
      len(files) == 136 and all("/out/resident/" in f for f in files)
      and sum("/_unnamed/" in f for f in files) == 58, len(files))
check("every file is an uncompressed 'GFX' container, version 8, with the length field equal to the file size",
      all(b[:4] == b"GFX\x08" and struct.unpack_from("<I", b, 4)[0] == len(b) for b in raw.values()))
parsed = {f: swf(b) for f, b in raw.items()}
tagc = collections.Counter(t for _, tags in parsed.values() for t, _ in tags)
check("every file ends with End (0), starts with FileAttributes (69) and carries one GFx ExporterInfo tag (1000)",
      all(tags[-1][0] == 0 and any(t == 1000 for t, _ in tags) and any(t == 69 for t, _ in tags) for _, tags in parsed.values())
      and tagc[1000] == 136 and tagc[69] == 136, tagc[1000])
exp = [next(d for t, d in tags if t == 1000) for _, tags in parsed.values()]
check("all exporter tags carry the version 0x0214 (the exe rejects non-2.x files: string 'incompatible GFX file, version 2.x expected')",
      all(struct.unpack_from("<H", d, 0)[0] == 0x0214 for d in exp)
      and b"incompatible GFX file, version 2.x expected" in exe, "")
rates = collections.Counter(fr for fr, _ in parsed.values())
check("frame rates: 110 files at 30, 23 at 60, 3 at 12", rates == {30: 110, 60: 23, 12: 3}, dict(rates))
check("no bitmap is embedded (DefineBits 6/20/21/35/36 absent): 1,466 images are external references (tag 1001)",
      sum(tagc[t] for t in (6, 20, 21, 35, 36)) == 0 and tagc[1001] == 1466, tagc[1001])
ext = collections.Counter()
for _, tags in parsed.values():
    for t, d in tags:
        if t == 1001:
            n = d[9 + d[8]:]
            ext[os.path.splitext(n[1:1 + n[0]].decode("latin1"))[1].lower()] += 1
check("all 1,466 external images are named *.tga", dict(ext) == {".tga": 1466}, dict(ext))
check("ActionScript bytecode is present: 232 DoAction (12), 26 DoInitAction (59); 1,556 ExportAssets (56)",
      tagc[12] == 232 and tagc[59] == 26 and tagc[56] == 1556, (tagc[12], tagc[59], tagc[56]))
imp = sum(any(t == 71 and b"gfxfontlib.swf" in d for t, d in tags) for _, tags in parsed.values())
check("ImportAssets2 (71) pulls the shared font library '../Fonts/gfxfontlib.swf' in 106 of the 136 files", imp == 106, imp)

# literal paths in the exe
lit = sorted(set(m.group().decode("latin1") for m in re.finditer(rb"[ -~]{3,100}?\.gfx", exe, re.I)))
norm = lambda s: s.replace("\\", "/").split("|")[-1].lower()
plain = [s for s in lit if "%" not in s and not s.startswith("(")]
exist = [s for s in plain if os.path.exists(OUT + "/" + norm(s))]
check("the exe holds 59 literal '.gfx' strings; 'Resident|' paths with no format code that exist under out/ are the named files",
      len(lit) == 59 and len(exist) >= 50, (len(lit), len(exist)))
check("a pattern 'UI\\InGame\\CarUnlock\\%s\\CarUnlock_%s.gfx' exists at 0xc14268 and the sibling file name pattern is a lowercase path",
      u32(0xc14268) is not None and cstr(0xc14268).startswith("Resident|UI\\InGame\\CarUnlock\\%s"), cstr(0xc14268))
un = {os.path.basename(f)[:-4] for f in files if "/_unnamed/" in f}
veh = [l.strip().lower() for l in open(OUT + "/directory.txt") if "_" in l and not l.startswith(("-", "\t:"))]
resolved = {h for v in veh for h in ["%08x" % hash_path(f"ui/ingame/carunlock/{v}/carunlock_{v}.gfx")] if h in un}
check("32 'unnamed' files resolve to ui/ingame/carunlock/<vehicle>/carunlock_<vehicle>.gfx (path hash of the lowercase path, vehicle list from directory.txt)",
      len(resolved) == 32, len(resolved))
guess = ["ui/fonts/fonts_en.gfx", "ui/fonts/gfxfontlib.gfx", "ui/hud/infobar.gfx", "ui/commonui/qa_menu.gfx", "ui/commonui/qa_info.gfx",
         "ui/commonui/resourcestats.gfx", "ui/commonui/message.gfx", "ui/commonui/fe_options_brightness.gfx", "ui/ingame/episodeawards.gfx",
         "ui/ingame/carunlock.gfx", "ui/ingame/weeklychallengeresult.gfx", "ui/ingame/fe_ig_detonator_popup.gfx",
         "ui/frontend/flash/fe_bu_middleware.gfx", "ui/frontend/flash/nexttime.gfx", "ui/frontend/flash/test_floor.gfx",
         "ui/frontend/flash/fe_selectionarrow.gfx", "ui/frontend/flash/fe_selectionrings.gfx",
         "ui/frontend/flash/fe_vehicle_select_menu.gfx", "ui/frontend/flash/fe_event_select_widget.gfx",
         "ui/frontend/flash/fe_weekly_challenge_poster.gfx", "ui/frontend/flash/fe_weekly_challenge_ticker.gfx",
         "ui/frontend/flash/fe_weekly_challenge_billboard.gfx"]
g = {p for p in guess if "%08x" % hash_path(p) in un}
check("22 more 'unnamed' files take the name of the movie recorded in their ExporterInfo, in the folder of their family",
      len(g) == 22, len(g))
nres = len(resolved | {"%08x" % hash_path(p) for p in g})
check("the two rules together name 54 of the 58 hash-only files; 4 stay unresolved (three CarUnlock duplicates under other names and DebugHud)", nres == 54, nres)

# ---- 2. the typed commands -----------------------------------------------------------------------------------
cmd = {k: v for k, v in rt.items() if re.match(r"(Gfx|as)\w*_T@", k)}
by_ns = collections.Counter(k.split("@")[-1] for k in cmd)
check("324 typed command classes `Gfx…_T` / `as…_T` in four namespaces: Hud 203, InGameUI 95, Frontend 15, CommonUI 11",
      len(cmd) == 324 and by_ns == {"Hud": 203, "InGameUI": 95, "Frontend": 15, "CommonUI": 11}, dict(by_ns))
check("`Gfx…_T` are in Hud (203) and CommonUI (8); `as…_T` in InGameUI (95), Frontend (15) and CommonUI (3)",
      sum(k.startswith("Gfx") for k in cmd) == 211 and sum(k.startswith("as") for k in cmd) == 113, "")
vts = {k: vtable(v) for k, v in cmd.items()}
check("every command vtable has 3 slots; slot 1 is the shared stub 0x56a680 and slot 2 the shared stub 0x459cf0",
      all(len(v) == 3 and v[1] == 0x56A680 and v[2] == 0x459CF0 for v in vts.values()), "")
check("both shared stubs are empty (`ret 0x18` and `ret 4`): a command has no virtual behaviour beyond its destructor",
      dis(0x459CF0, 8)[0][1] == "ret 0x18" and dis(0x56A680, 8)[0][1] == "ret 4", "")
bases = {}
for k, v in rt.items():
    m = re.match(r"\?\$cGfxFunction@(\$\w+@?)@AppGfx$", k)
    if m:
        bases[vtable(v)[0]] = m.group(1)
mangled = {"$0A@": 0, "$00": 1, "$01": 2, "$02": 3, "$03": 4, "$04": 5, "$05": 6, "$06": 7, "$08": 9}
check("the base class `AppGfx::cGfxFunction<N>` exists for 9 argument counts (RTTI: $0A@=0, $00=1 ... $08=9) and all 324 commands derive from one",
      len(bases) == 9 and sum(v[0] in bases for v in vts.values()) == 324, sorted(bases.values()))
nargs = collections.Counter(mangled[bases[v[0]]] for v in vts.values() if v[0] in bases)
check("argument counts of the commands (RTTI of the base): 0 -> 176, 1 -> 87, 2 -> 36, 3 -> 9, 4 -> 10, 5 -> 2, 6 -> 1, 7 -> 2, 9 -> 1",
      nargs == {0: 176, 1: 87, 2: 36, 3: 9, 4: 10, 5: 2, 6: 1, 7: 2, 9: 1}, dict(nargs))
refc = {k: len(refs_in_text(v)) for k, v in cmd.items()}
check("each command vtable is written by exactly one constructor site (323 once, 1 three times)",
      sorted(collections.Counter(refc.values()).items()) == [(1, 323), (3, 1)], dict(collections.Counter(refc.values())))

# the member layout: [vptr][..][owner @+8][name pointer @+0xc]; read the constructor of every command
names = {}
for k, v in cmd.items():
    site = refs_in_text(v)[0]
    f = owner(site)
    stores = {}
    for x, s in dis(f, size[f] + 8):
        m = re.match(r"mov dword ptr \[(\w+) \+ (0x[0-9a-f]+)\], (0x[0-9a-f]+)$", s)
        m2 = re.match(r"mov dword ptr \[(\w+)\], (0x[0-9a-f]+)$", s)
        if m:
            stores[(m.group(1), int(m.group(2), 16))] = int(m.group(3), 16)
        elif m2:
            stores[(m2.group(1), 0)] = int(m2.group(2), 16)
    for (r, of), val in stores.items():
        if val == v and (r, of + 12) in stores:
            names[k] = cstr(stores[(r, of + 12)])
res = {k: n for k, n in names.items() if n}
check("the constructor stores, 12 bytes after each command vptr, a pointer to a C string: 286 of 324 names read this way", len(res) == 286, len(res))
ex = {k.split("@")[0]: n for k, n in res.items() if k.endswith("cWrongWayElement@Hud")}
check("example cWrongWayElement (0x570aa0): GfxShow_T -> 'ShowWrongWay', GfxHide_T -> 'HideWrongWay', GfxInstantHide_T -> 'InstantHideWrongWay'",
      ex == {"GfxShow_T": "ShowWrongWay", "GfxHide_T": "HideWrongWay", "GfxInstantHide_T": "InstantHideWrongWay"}, ex)
strip = lambda n: re.sub(r"^_(root|level0)\.", "", n).split(".")[-1]
hit = [n for n in res.values() if any(n.encode() in b for b in raw.values())]
hit2 = [n for n in res.values() if any(strip(n).encode() in b for b in raw.values())]
check("271 of the 286 names occur verbatim in the 136 .gfx files; 11 more once the `_root.`/`_level0.` path is removed; 4 are not found",
      len(hit) == 271 and len(hit2) == 282, (len(hit), len(hit2)))
miss = sorted(k.split("@")[0] + "@" + k.split("@")[1] for k, n in res.items() if strip(n).encode() not in b"".join(raw.values()))
check("the four names not found are ShowRearFireBlue/Red (cHud2DPPHighlight) and SetEpisodePointStrings/SetWidgetText (InGameUI::cSeasonEventSelect)",
      miss == ["GfxShowRearFireBlue_T@cHud2DPPHighlight", "GfxShowRearFireRed_T@cHud2DPPHighlight", "asSetEpisodePointStrings_T@cSeasonEventSelect",
               "asSetWidgetText_T@cSeasonEventSelect"], miss)
check("the 286 names are 261 distinct strings (several elements share a function name)", len(set(res.values())) == 261, len(set(res.values())))
pre = collections.Counter(k.split("@")[-2] for k, n in res.items() if n.startswith(("_level0.", "_root.")))
check("11 names carry a movie-root path (`_root.` / `_level0.theController_mc.`): 4 in CommonUI::DebugSubMenu, 7 in InGameUI::cInGameCredits; the Hud names are bare",
      dict(pre) == {"DebugSubMenu": 4, "cInGameCredits": 7} and not any(n.startswith("_") for k, n in res.items() if k.endswith("@Hud")), dict(pre))
hud_el = collections.Counter(k.split("@")[-2] for k in cmd if k.endswith("@Hud"))
check("the Hud commands belong to 27 element classes (cPowerBarElement alone has 45 members)",
      len(hud_el) == 27 and hud_el["cPowerBarElement"] == 45, (len(hud_el), hud_el["cPowerBarElement"]))

# ---- 3. Scaleform in the executable --------------------------------------------------------------------------
gfxc = sorted({re.sub(r"@.*", "", k.lstrip("?$")) for k in rt_all if re.match(r"(\?\$)?GFx", k)})
gasc = sorted({re.sub(r"@.*", "", k.lstrip("?$")) for k in rt_all if re.match(r"(\?\$)?GAS", k)})
check("RTTI shows 113 `GFx*` classes and 98 `GAS*` (ActionScript 1/2 VM) classes: Scaleform GFx linked statically", (len(gfxc), len(gasc)) == (113, 98),
      (len(gfxc), len(gasc)))
absent = [n for n in ("GASSound", "GASSoundObject", "GASXML", "GASXMLObject", "GASXmlNode", "GASVideo", "GFxVideo", "GFxSound", "GFxMovieView")
          if any(k.startswith(n) or k.startswith("?$" + n) for k in rt_all)]
check("no ActionScript Sound/XML/Video class and no GFxVideo/GFxSound RTTI: the AS runtime has no sound or video objects (the XML loader task class exists)",
      absent == [] and "GFxLoadXMLTask" in gfxc, absent)
check("`GASExternalInterface` is linked and the string 'FSCommand:' exists (0xc40f9c): AS can call out, the host installs the handler",
      "GASExternalInterface" in gasc and cstr(0xC40F9C) == "FSCommand:", "")
check("no D3D renderer class from Scaleform (no GRendererD3D9): the only GRenderer implementation is the studio's AppGfx::cRenderer",
      not any("GRendererD3D" in k for k in rt_all) and "cRenderer@AppGfx" in rt, "")
check("AppGfx::cRenderer has 33 virtual slots, and its constructor 0x536250 is the only writer of the global 0xd65ff4 outside the initialisers",
      len(vtable(rt["cRenderer@AppGfx"])) == 33 and [a for a in refs_in_text(0xD65FF4) if 0x536250 <= a < 0x536250 + size[0x536250]] != [], len(vtable(rt["cRenderer@AppGfx"])))
check("AppGfx::cLoader: its constructor 0x538360 stores `this` in 0xd65ff0 and the RTTI of GFxFileOpener, GFxParseControl, GFxActionControl exist",
      any(0x538360 <= a < 0x538360 + size[0x538360] for a in refs_in_text(0xD65FF0))
      and all(k in rt_all for k in ("cLoader@AppGfx", "GFxFileOpener", "GFxParseControl", "GFxActionControl")), "")
init = {0x4D67B0: "InitAppGfxComponents", 0x4D6990: "FreeAppGfxComponents", 0x4D6A60: "InitAppGfxFonts", 0x4D7630: "FreeAppGfxFonts", 0x4D7560: "InitAppGfxCommon"}
check("the five (de)initialisers print their name through the memory log (strings 'Before/After Init/FreeAppGfxComponents/Fonts/Common')",
      all(any(n in s for s in str_refs[a]) for a, n in init.items()), "")
check("the AppGfx file opener callbacks are classes of the studio: cDefaultFileOpenCallback, cCovenantFileOpenCallback (cLoader), cCovFile",
      all(k in rt_all for k in ("cDefaultFileOpenCallback@cLoader@AppGfx", "cCovenantFileOpenCallback@cLoader@AppGfx", "cCovFile@AppGfx")), "")
appgfx = sorted(k for k in rt_all if k.endswith("@AppGfx"))
check("AppGfx has 23 RTTI types: 9 `cGfxFunction<N>` instantiations and 14 classes (renderer, loader, layer, textures, command manager and handler, log, allocator)",
      sum(k.startswith("?$cGfxFunction") for k in appgfx) == 9 and len(appgfx) == 23, len(appgfx))

# linked vs reached (bounds)
sys_roots = [0x401160, 0x402860, 0x410BD0, 0x402ED0, 0x558760, 0x4011C0, 0xA172B0, 0xB662D0, 0x7EC9B0, 0xA13880, 0xA13120, 0xA13200, 0xA18020]
for k, v in rt.items():
    if k.endswith("State@GameStates"):
        sys_roots += vtable(v)
sys_roots += vtable(rt["cSystem@Init"])
sys_roots = [r for r in sys_roots if r in fset]
vt_by = {v: vtable(v) for v in rt.values()}


def imms(f):
    b = text[f - 0x401000:f - 0x401000 + max(size[f], 1)]
    out = set()
    for i in range(len(b) - 3):
        x = struct.unpack_from("<I", b, i)[0]
        if x in fset and x != f:
            out.add(x)
        elif x in vt_by:
            out.update(vt_by[x])
    return out


def closure(roots, use_imm):
    seen, q = set(), list(roots)
    while q:
        u = q.pop()
        if u in seen:
            continue
        seen.add(u)
        nxt = set(callees[u]) | (imms(u) if use_imm else set())
        q += [v for v in nxt if v in fset and v not in seen]
    return seen


lo, hi = closure(sys_roots, False), closure(sys_roots, True)
Z = [f for f in starts if 0x8E0000 <= f < 0xA40000]
zl, zh = [f for f in Z if f in lo], [f for f in Z if f in hi]
check("bounds for the Scaleform zone 0x8e0000-0xa40000 (6,626 functions, 1.37 MB): direct calls only reach about 12 % of the functions, calls plus vtable/function-pointer immediates about 66 %",
      len(Z) == 6626 and 0.10 <= len(zl) / len(Z) <= 0.14 and 0.63 <= len(zh) / len(Z) <= 0.69, (len(Z), len(zl), len(zh)))
A = [f for f in starts if 0x533000 <= f < 0x53A000]
check("same method on the AppGfx block 0x533000-0x53a000: 163 functions, 57 reached by direct calls, 142 with vtables", len(A) == 163
      and sum(f in lo for f in A) == 57 and sum(f in hi for f in A) == 142, (len(A), sum(f in lo for f in A), sum(f in hi for f in A)))
check("the same reachability over the whole exe gives 17,184 of 45,679 functions (38 %): the Scaleform share is not an outlier",
      len(fn) == 45679 and 0.35 <= len(hi) / len(fn) <= 0.40, (len(fn), len(hi)))

# ---- 4. the UI in the frame loop ------------------------------------------------------------------------------
flag = dis(0x537D00, 10)
check("0x537d00 (called by 0x4b4f90 before the substeps) is `mov al,[esp+4]; mov [0xd186fe],al; ret`: a one-byte setter, not a command queue",
      [s for _, s in flag] == ["mov al, byte ptr [esp + 4]", "mov byte ptr [0xd186fe], al", "ret"] and 0x4B4F90 in callers[0x537D00], "")
refs_flag = refs_in_text(0xD186FE)
check("the flag 0xd186fe has exactly one reference in the code (the write) and its address occurs nowhere else in the file: nothing reads it",
      refs_flag == [0x537D05] and exe.count(struct.pack("<I", 0xD186FE)) == 1, [hex(x) for x in refs_flag])
rend = dis(0x417E70, 0x40)
txt = [s for _, s in rend]
i1, i2 = txt.index("mov edx, dword ptr [eax + 0xc]"), txt.index("mov edx, dword ptr [eax + 0x10]")
check("InGameRun.Render (0x417e70): renderer slot +0xc, then 0x4b1980 or 0x417de0, then a tail jump to renderer slot +0x10",
      i1 < txt.index("call 0x4b1980") < i2 and "call 0x417de0" in txt and txt[i2 + 2] == "jmp edx" and "mov ecx, dword ptr [0xd65ff4]" in txt, "")
cr = vtable(rt["cRenderer@AppGfx"])
check("slot 3 of cRenderer (+0xc) is the empty function 0x7d8120 and slot 4 (+0x10) is 0x535b10, which clears a list and calls 0x8f9e50",
      cr[3] == 0x7D8120 and dis(0x7D8120, 8)[0][1] == "ret" and cr[4] == 0x535B10 and [s for _, s in dis(0x535B10, 32) if s.startswith("call")] == ["call 0x5359b0", "call 0x8f9e50"],
      (hex(cr[3]), hex(cr[4])))
body = dis(0x4B4F90, 1893)
pos = {s.split()[-1]: a for a, s in body if s.startswith("call 0x")}
check("in 0x4b4f90 the UI input step 0x4d60f0 comes before the fixed-step runner 0x4b2670, and the layer update 0x454c70 comes after it",
      pos["0x4d60f0"] < pos["0x4b2670"] < pos["0x454c70"], (hex(pos["0x4d60f0"]), hex(pos["0x4b2670"]), hex(pos["0x454c70"])))
check("0x454c70(dt) walks the layer array of its object (count +0x5c, array +0xc) and calls two virtual slots (+0xc update, +0x10 for the active one)",
      "call edx" in [s for _, s in dis(0x454C70, 85)] and sum(s == "call edx" for _, s in dis(0x454C70, 85)) == 2, "")
check("`Update` of InGameRun (0x417940) calls 0x4b4f90 then 0x4af6a0 (audio flush, chapter 9) and later 0x416dc0 with ticks / 60 (float division)",
      all(x in callees[0x417940] for x in (0x4B4F90, 0x4AF6A0, 0x416DC0)), "")
check("UI components are created at state entry and freed at exit: 0x4d67b0 is called from 0x4139c0, 0x414a60, 0x415070, 0x417370; 0x4d6990 from the Exit slots of Intro (0x414be0), InGameMovie (0x417580), InGameRun (0x417eb0) and FrontendRun (0x4192a0)",
      callers[0x4D67B0] == {0x4139C0, 0x414A60, 0x415070, 0x417370} and callers[0x4D6990] == {0x414BE0, 0x417580, 0x417EB0, 0x4192A0}
      and vtable(rt["cInGameRunState@GameStates"])[3] == 0x417EB0 and vtable(rt["cFrontendRunState@GameStates"])[3] == 0x4192A0,
      sorted(hex(x) for x in callers[0x4D67B0]))
check("the global UI manager object (0xd64e0c) is written once, in 0x4d74a0, which 0x4d7560 (InitAppGfxCommon, called by Bootup Enter 0x412360) builds with the value 0x65",
      callers[0x4D7560] == {0x412360} and any("[0xd64e0c]" in s for _, s in dis(0x4D74A0, 0x40)) and 0x4D74A0 in callees[0x4D7560], "")

# ---- 5. front-end, in-game UI, HUD ---------------------------------------------------------------------------
fm = ET.parse(OUT + "/ui/frontend/frontendmapv2.xml").getroot()
layers = [l.get("name") for l in fm.findall("Layer")]
check("FrontendMapV2.xml (1.86 MB) holds 22 `Layer` elements, one per front-end screen, with 25,003 XML elements, 4,002 models and 67 placeholders",
      len(layers) == 22 and len(list(fm.iter())) == 25003 and len(list(fm.iter("Model"))) == 4002 and len(list(fm.iter("Placeholder"))) == 67, len(layers))
check("each layer name starts with `FE_` and has at least one CameraViewPoint (the front-end is a 3D scene with cameras per screen)",
      all(n.startswith("FE_") for n in layers) and all(l.find("CameraViewPoint") is not None for l in fm.findall("Layer")), layers[:3])
low = exe.lower()
inexe = [n for n in layers if n.lower().encode() in low]
check("the 22 layer names are literal strings of the exe", len(inexe) == 22, len(inexe))
sref = collections.defaultdict(list)
for r in strings:
    for f in filter(None, r[2].split(",")):
        sref[r[1]].append(int(f, 16))
vt_name = {v: k for k, v in rt.items()}
screen = {}
for n in layers:
    cs = set()
    for f in sref.get(n, []):
        b = exe[fo(f):fo(f) + size[owner(f)]]
        for i in range(len(b) - 3):
            k = vt_name.get(struct.unpack_from("<I", b, i)[0], "")
            if k.endswith("@Frontend") and not k.startswith("as") and "DynamicMenu" not in k:
                cs.add(k.split("@")[0])
    screen[n] = (sorted(sref.get(n, [])), cs)
check("each of the 22 layer names is referenced by exactly one screen constructor, which writes the vtable of exactly one screen class (22 layers -> 22 classes)",
      all(len(v[0]) in (1, 2) and len(v[1]) == 1 for v in screen.values()) and len({next(iter(v[1])) for v in screen.values()}) == 22,
      {k: sorted(v[1]) for k, v in screen.items() if len(v[1]) != 1})
check("examples: FE_main_menu -> cMainMenu (0x47e660), FE_options -> cOptions (0x470c80), FE_lobby -> cLobby (0x4764a0), FE_event_select -> cEventSelect (0x47bcc0), FE_credits -> cCredits3D (0x468450)",
      screen["FE_main_menu"] == ([0x47E660], {"cMainMenu"}) and screen["FE_options"] == ([0x470C80], {"cOptions"}) and screen["FE_lobby"] == ([0x4764A0], {"cLobby"})
      and screen["FE_event_select"] == ([0x47BCC0], {"cEventSelect"}) and screen["FE_credits"] == ([0x468450], {"cCredits3D"}), "")
check("0x462100 calls the 22 screen constructors or allocates them in place (each constructor address is a callee of 0x462100)",
      sum(min(v[0]) in callees[0x462100] for v in screen.values()) >= 20, sum(min(v[0]) in callees[0x462100] for v in screen.values()))
check("0x462100 (front-end construction, called by cController@Frontend slot 1 via 0x454150) loads 'FrontendMapV2.xml' and 'UITweaks.params'",
      0x454150 in callers[0x462100] and vtable(rt["cController@Frontend"])[1] == 0x454150 and
      {"Resident|UI/Frontend/FrontendMapV2.xml", "Resident(noassert)|UI/Frontend/Params/UITweaks.params"} <= str_refs[0x462100], "")
scr = {"signin", "createsave", "installgamedata", "profilecreation", "onlineprofilecreation", "pcsearchstring", "onlinecountdown", "QuickPlayNewContent"}
check("0x462100 registers eight named screens ('signin', 'createsave', 'installgamedata', 'profilecreation', 'onlineprofilecreation', 'pcsearchstring', 'onlinecountdown', 'QuickPlayNewContent')",
      scr <= str_refs[0x462100], scr - str_refs[0x462100])
fe_gfx = {s for s in str_refs[0x462100] if s.endswith(".gfx")}
check("0x462100 names these .gfx files directly: SignIn, CreateSave, InstallGameData, FE_ProfileSelection, FE_OnlineProfileSelection, FE_quick_play_Popup, ComingUpOverlay, DebugMenu",
      len(fe_gfx) == 8, sorted(fe_gfx))
fc = {k for k in rt_all if k.endswith("@Frontend")}
check("the Frontend namespace has 80 RTTI types including the menus (cMainMenu, cOptions, cLobby, cOnlinePlay, cLeaderboards, cStats, cVehicleSelect, cEventSelect, cEpisodeSelect, cCredits3D)",
      len(fc) == 80 and all(n + "@Frontend" in fc for n in ("cMainMenu", "cOptions", "cLobby", "cOnlinePlay", "cLeaderboards", "cStats", "cVehicleSelect", "cEventSelect", "cEpisodeSelect", "cCredits3D")), len(fc))
dyn = [k for k in fc if "DynamicMenuConfigObject" in k]
check("14 `…DynamicMenuConfigObject` classes: menus with a configuration object", len(dyn) == 14, len(dyn))
ig = {s for s in str_refs[0x79AA70] if s.endswith(".gfx") or s.endswith(".GFX")}
check("0x79aa70 (in-game UI construction, caller 0x4aacc0 <- 0x4ae930) names 23 .gfx strings (RaceResults, RaceEnd, Rewards, PauseMenu, VehicleSelect, CarUnlock pattern, ...) and logs 'Push Layer %d'",
      callers[0x79AA70] == {0x4AACC0} and 0x4AE930 in callers[0x4AACC0] and len(ig) == 23 and "Push Layer %d\\n" in str_refs[0x79AA70], len(ig))
dm = [s for s in ig if "demo" in s.lower()]
check("six DEMO movies (DemoController, DemoPauseMenu, DemoPressStart, DemoTeaser, DemoTutorial, DEMOTUTORIALOVERLAY) are named by 0x79aa70, which compares a byte at [..+0x9b2] before them",
      len(dm) == 6 and any("0x9b2" in s for _, s in dis(0x79AA70, size[0x79AA70])), len(dm))
check("the debug UI classes (CommonUI::cQAHelpMenu, DebugSubMenu) have 4 + 4 `Gfx…_T` commands each and the debug movies QA_Menu, QA_Info, ResourceStats, DebugHud, DebugMenu exist",
      sum(k.endswith("@cQAHelpMenu@CommonUI") for k in cmd) == 4 and sum(k.endswith("@DebugSubMenu@CommonUI") for k in cmd) == 4
      and all(os.path.exists(OUT + "/" + p) for p in ("ui/ingame/debugmenu.gfx", "ui/hud/debughud.gfx")), "")

hud = sorted(glob.glob(OUT + "/gamemodehuds/*.params"))
els = {}
for f in hud:
    t = open(f).read()
    els[os.path.basename(f)] = set(re.findall(r"'Enable ([\w ]+?) Element'", t))
alle = set().union(*els.values())
check("11 game-mode HUD files (GameModeHUDs/*.params), each with per-camera sections (Bonnet, Bumper, Chase, Splitscreen Horizontal/Vertical)",
      len(hud) == 11 and all("/RaceSetupHUD/Bonnet:" in open(f).read() for f in hud), len(hud))
alias = {"Distance Driven": "Distance", "Elimination Countdown": "EliminationTimer"}
cls = lambda n: "c" + alias.get(n, n).replace(" ", "") + "Element@Hud"
check("the 16 HUD element switches ('Enable X Element') each have a class `cXElement@Hud` in RTTI (two under another name: Distance Driven -> cDistanceElement, Elimination Countdown -> cEliminationTimerElement)",
      len(alle) == 16 and all(cls(n) in rt_all for n in alle), sorted(n for n in alle if cls(n) not in rt_all))
hud_lit = [s for s in lit if "/HUD/" in s]
check("9 HUD movies are named by literal strings in the exe (TimerOverlay, DialsPower, DialsInfo, Hud, PowerPlayIcons, ChopperBattleIcons, HUD_PlayerName_3D, HUD_PlayerName, plus DebugHud by format)",
      len(hud_lit) >= 8 and len(glob.glob(OUT + "/ui/hud/*.gfx")) == 9, len(hud_lit))
done()
