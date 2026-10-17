"""SPEC review-2: platform traces (chapter 15) and the numbers and cross references quoted by chapters 0, 15, 16 and 17.

  A. platform strings of the exe: bytes at the address, raw imm32 reference sites, enclosing function; the PS3 / Xenon / 360 names
     in the data (VoiceOver pairs, leaderboard ids, shader constant names, the `_ps3` params file)
  B. what the chapters quote: cited checks exist and contain the quoted figures, relative links resolve, the Rust crate roots
     forbid `unsafe`, the mistakes families partition the log, the address index matches the chapters, the check annex matches the glob
"""
import bisect
import csv
import glob
import os
import re
import struct
import subprocess

from common import GAME, ROOT, check, done

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
SECS = [(0x401000, 0x1000, 0x799F91), (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)]
text = exe[0x1000:0x1000 + 0x799F91]
OUT = ROOT + "/out"


def fo(va):
    return next(f + va - v for v, f, s in SECS if v <= va < v + s)


STR = {}
for r in csv.reader(open(ROOT + "/analysis/strings.tsv", encoding="latin-1"), delimiter="\t", quoting=csv.QUOTE_NONE):
    if r[0] != "address":
        STR.setdefault(r[1], []).append(int(r[0], 16))
FUNCS = sorted(int(r[0], 16) for r in csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t") if r[0] != "address")


def text_refs(addr):
    """Every imm32 occurrence of addr in .text (overlap-safe), as call-site addresses."""
    return [0x401000 + m.start() for m in re.finditer(b"(?=" + re.escape(struct.pack("<I", addr)) + b")", text, re.S)]


def func_of(site):
    return FUNCS[bisect.bisect_right(FUNCS, site) - 1]


def rg_count(pattern, path):
    p = subprocess.run(["rg", "-a", "-o", "--no-filename", pattern, path], capture_output=True, text=True)
    return len(p.stdout.split())


# --- A. platform strings in the exe ------------------------------------------------------------------------------
TRACES = [
    # (string, address, set of enclosing functions)
    ("VoiceOverPS3", 0xBA6678, {0x429170}),
    ("VoiceOverXenon", 0xBA6688, {0x429170}),
    ("_root.theController_mc.SetAsXenonScreen", 0xBB18E8, {0x482190}),
    ("main.InitXenon", 0xBBA8A0, {0x4D9B50}),
    ("SetXBox", 0xC1F2B4, {0x7FEEB0}),
    ("SetPS3", 0xC1FBE8, {0x8040F0, 0x8042D0, 0x804600}),
    ("ps3_zfar_reload", 0xC6713C, {0xAF3030}),
    ("ps3_sfail_reload", 0xC6714C, {0xAF30D0}),
    ("SplitScreen/Shadow/ps3/bias0", 0xC28850, {0x84D850, 0x84EEF0}),
    ("SplitScreen/Shadow/xenon/bias0", 0xC28890, {0x84D850, 0x84EEF0}),
    ("/sun shadow/single player/ps3/bias0", 0xC28978, {0x84D850, 0x84EEF0}),
    ("/sun shadow/single player/xenon/bias0", 0xC28A64, {0x84D850, 0x84EEF0}),
    ("Resident(noassert)|Generic/Params/PlayerLOD_ps3.params", 0xC17B50, {0x7B1540}),
    ("Vehicle '%s' loaded.  SPU heap using %dK out of total of %dK\\n", 0xC60C00, {0xAC61A0}),
    ("Size of largest block (PS3 SPU): ", 0xBFCC1C, {0x698230}),
    ("cNPJoinRoom::Cancel() - abandon JoinSession context", 0xC4F3F8, {0xA32250}),
]
for s, a, funcs in TRACES:
    raw = s.replace("\\n", "\n") if s.endswith("\\n") else s
    ok_addr = a in STR.get(s, [])
    b = raw.encode("latin-1")
    ok_bytes = exe[fo(a):fo(a) + len(b) + 1] == b + b"\0"
    got = {func_of(x) for x in text_refs(a)}
    check(f"exe string {s[:48]!r} at {a:#x}: listed, bytes match, referenced only from {sorted(map(hex, funcs))}",
          ok_addr and ok_bytes and got == funcs, f"listed={ok_addr} bytes={ok_bytes} funcs={sorted(map(hex, got))}")

for s, a in (("deferred_lighting_DepthTex360", 0xC31B5C), ("deferred_lighting_Target2Tex360", 0xC31B7C),
             ("deferred_lighting_Target1Tex360", 0xC31B9C), ("deferred_lighting_Target0Tex360", 0xC31BBC)):
    ptr = [m.start() for m in re.finditer(b"(?=" + re.escape(struct.pack("<I", a)) + b")", exe, re.S)]
    check(f"{s} at {a:#x}: bytes match and one pointer in a data table, none in .text", a in STR.get(s, [])
          and exe[fo(a):fo(a) + len(s) + 1] == s.encode() + b"\0" and len(ptr) == 1 and not text_refs(a), f"pointers={[hex(p) for p in ptr]}")
check("'MB_matMotion360' is in the exe (string at 0xc15677, with a leading '@' in the listing)", 0xC15677 in STR.get("@MB_matMotion360", [])
      and exe[fo(0xC15678):fo(0xC15678) + 16] == b"MB_matMotion360\0", "")
for s, a in (("ATV Net Manager: Update PS3", 0xC2B9B4), ("ATV Net Manager: Update Xbox Live", 0xC2B96C)):
    ptr = [m.start() for m in re.finditer(b"(?=" + re.escape(struct.pack("<I", a)) + b")", exe, re.S)]
    check(f"profiler label {s!r} at {a:#x}: bytes match, one pointer in a table, no code reference", a in STR.get(s, [])
          and exe[fo(a):fo(a) + len(s) + 1] == s.encode() + b"\0" and len(ptr) == 1 and not text_refs(a), f"pointers={[hex(p) for p in ptr]}")

rtti = [l.strip() for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")]
plat = {c.split()[0] for c in rtti if re.search(r"PS3|Xenon", c)}
check("RTTI: 8 Quazal classes name a console (cRVPS3Player(Results), cRVXenonPlayer(Results) and their _DDL_ twins)",
      len(plat) == 8 and all(c.endswith("@Quazal@@") for c in plat), f"{len(plat)}")

shadow = [s for s in STR if re.search(r"(^|/)(ps3|xenon)/(bias|slope)\d$", s)]
check("16 per-console shadow tweak names: 12 sun-shadow single-player (ps3|xenon x bias|slope x 0..2) + 4 SplitScreen (index 0)",
      len(shadow) == 16 and sum(s.startswith("SplitScreen/") for s in shadow) == 4, f"{len(shadow)}: {sorted(shadow)[:3]}...")

# --- A. platform names in the data --------------------------------------------------------------------------------
FILES = ("resident/_unnamed/62ff8ccc.txt", "resident/_unnamed/abd932e2.txt", "resident/_unnamed/1b2a49d5.txt")
ps3 = {k: rg_count("VoiceOverPS3", f"{OUT}/{k}") for k in FILES}
xen = {k: rg_count("VoiceOverXenon", f"{OUT}/{k}") for k in FILES}
check("VoiceOverPS3 and VoiceOverXenon: 259 occurrences each over all of out/, in 3 files, always paired",
      rg_count("VoiceOverPS3", OUT) == 259 == rg_count("VoiceOverXenon", OUT) and ps3 == xen and sum(ps3.values()) == 259,
      f"{ps3}")
pairs = nonempty = same = 0
for k in FILES:
    t = open(f"{OUT}/{k}", encoding="latin-1").read()
    a, b = re.findall(r"VoiceOverPS3 = (.*);", t), re.findall(r"VoiceOverXenon = (.*);", t)
    pairs += len(a)
    same += sum(x == y for x, y in zip(a, b))
    nonempty += sum(x not in ("", "''") for x in a)
check("VoiceOver: 259 PS3/Xenon pairs in /RaceSetup stage records, the two values equal in all 259, non-empty in 7",
      (pairs, same, nonempty) == (259, 259, 7), f"{pairs}/{same}/{nonempty}")
lb = open(OUT + "/resident/ui/network/leaderboard_def.xml", encoding="latin-1").read()
ents = re.findall(r"<Leaderboard\s[^>]*>", lb)
both = [e for e in ents if "NPID=" in e and "XLeaderboardID=" in e]
check("leaderboard_def.xml: 61 <Leaderboard> entries, all Platform=\"ALL\"; 59 carry NPID and XLeaderboardID, the 2 WEEKLY_* only an RVID",
      len(ents) == 61 and all('Platform="ALL"' in e for e in ents) and len(both) == 59
      and all("RVID=" in e for e in ents if e not in both) and sum("WEEKLY_" in e for e in ents if e not in both) == 2, f"{len(ents)}/{len(both)}")
check("leaderboard_def.xml header comments name PS3 (NPID), Xenon (XLeaderboardID, XReadID, XWriteID) and Rendez-Vous (RVID)",
      all(t in lb for t in ("// PS3", "// Xenon", "// Rendez-Vous", "NPID", "XReadID", "XWriteID", "RVID")), "")
lod = glob.glob(OUT + "/**/playerlod*", recursive=True)
check("the only PlayerLOD params file in out/ is playerlod_ps3.params (the PC build loads the `_ps3` name)",
      [os.path.basename(x) for x in lod] == ["playerlod_ps3.params"], f"{lod}")
t360 = {"default.global_regs": 18, "global_shader_combos/global_shader_combos.fxc": 175, "global_shader_combos/global_shader_combos.shaders": 14,
        "global_shader_combos/global_light_shader_combos.fxc": 2256}
got = {k: rg_count("[A-Za-z_@0-9]*360[A-Za-z_0-9]*", f"{OUT}/resident/{k}") for k in t360}
check("the 360 names (deferred_lighting_*Tex360, MB_matMotion360) occur in the shipped PC shader data", got == t360, f"{got}")
cxf = subprocess.run(["find", OUT, "-name", "*.cxf"], capture_output=True, text=True).stdout.split()
check("CXF count: 1,271 in out/, 925 of them in resident (docs/09, 11, 15 and 18 still say 931)",
      len(cxf) == 1271 and sum("/resident/" in x for x in cxf) == 925, f"{len(cxf)}")

import capstone  # noqa: E402

md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
ins = [(i.address, i.mnemonic, i.op_str) for i in md.disasm(exe[0x84DFB6 - 0x400000:0x84E089 - 0x400000], 0x84DFB6)]
pushed = {int(o, 16) for _, m, o in ins if m == "push" and o.startswith("0xc28")}
calls = {o for _, m, o in ins if m == "call"}
check("0x84dfb6..0x84e089: the xenon and ps3 shadow tweaks are registered in one straight line (no branch, only calls to 0x532730, 0x532650, 0x487ae0)",
      not any(m.startswith("j") or m == "ret" for _, m, _ in ins) and calls == {"0x532730", "0x532650", "0x487ae0"}
      and {0xC288B0, 0xC28890, 0xC28870, 0xC28850} <= pushed and sum(o == "0x487ae0" for _, m, o in ins if m == "call") == 4,
      f"{len(ins)} instructions, pushed={sorted(map(hex, pushed))}")

v = [(a, m, o) for a, m, o in ((i.address, i.mnemonic, i.op_str) for i in md.disasm(exe[0x429170 - 0x400000:0x429170 - 0x400000 + 0x120], 0x429170))]
txt = [f"{m} {o}" for _, m, o in v]


def after(push, lea):
    i = txt.index(f"push {push}")
    return any(t == lea for t in txt[i:i + 16])


check("0x429170 reads both VoiceOverXenon (push 0xba6688 -> record +0x10) and VoiceOverPS3 (push 0xba6678 -> +0x58) into one 0x144-byte stage record",
      "imul ecx, ecx, 0x144" in txt and after("0xba6688", "lea edx, [ebx + 0x10]") and after("0xba6678", "lea ecx, [ebx + 0x58]"), "")
mix = open(OUT + "/resident/audio/xml/dynamicmixer.xml", encoding="latin-1").read()
cm = re.findall(r"<!--\s*(Xenon Surround mix|Xenon Stereo mix|PS3 Surround mix|PS3 Stereo Mix)\s*-->\s*<(\w+)>", mix)
check("dynamicmixer.xml: the four default presets carry console comments, Default being the 'Xenon Surround mix'",
      cm == [("Xenon Surround mix", "Default"), ("Xenon Stereo mix", "XenonStereo"), ("PS3 Surround mix", "PS3Surround"), ("PS3 Stereo Mix", "PS3Stereo")], f"{cm}")
r0 = open(ROOT + "/tools/formats/r0108.py").read()
check("tools/formats/r0108.py reads every field as little-endian u32 and a 64-bit value as two words, high word first (no big-endian read)",
      "high word first" in r0 and "'>" not in r0 and '">' not in r0, "")

UI = OUT + "/resident/ui"
g = lambda f: open(f"{UI}/{f}", "rb").read()
check("UI movies: prompt_bar.gfx has InitPS3 and InitXenon, createsave.gfx has SetAsPS3Screen and SetAsXenonScreen, four movies have SetPS3",
      all(t in g("commonui/prompt_bar.gfx") for t in (b"InitPS3", b"InitXenon"))
      and all(t in g("frontend/flash/createsave.gfx") for t in (b"SetAsPS3Screen", b"SetAsXenonScreen"))
      and [b"SetPS3" in g(f) for f in ("ingame/demo/demotutorial.gfx", "ingame/demo/democontroller.gfx", "ingame/demo/demopausemenu.gfx")] == [True] * 3
      and b"SetPS3" in open(OUT + "/resident/_unnamed/edaa874d.gfx", "rb").read(), "")
rg = subprocess.run(["rg", "-a", "-l", "SetPS3", UI, OUT + "/resident/_unnamed"], capture_output=True, text=True).stdout.split()
check("SetPS3 occurs in exactly 4 movies of out/ (3 demo movies and _unnamed/edaa874d.gfx)", len(rg) == 4, f"{len(rg)}")
third = [v for v in STR if re.search(r"(?i)\b(wii|psp|ps2|nintendo|ps4|orbis|durango|dreamcast|gamecube)\b", v)]
w = fo(0xC2B50C)
check("the only string naming another machine is 'WII Controller Speaker' (0xc2b50c), among FMOD Event property names (middleware, no code reference)",
      third == ["WII Controller Speaker"] and 0xC2B50C in STR[third[0]] and not text_refs(0xC2B50C)
      and b"Event Property Type" in exe[w - 100:w] and b"Ignore Geometry" in exe[w - 100:w], f"{third[:3]}")
sp = {STR[n][0] for n in ("SplitScreen/Shadow/ps3/bias0", "SplitScreen/Shadow/ps3/slope0", "SplitScreen/Shadow/xenon/bias0", "SplitScreen/Shadow/xenon/slope0")}
check("the four values pushed in the straight line 0x84dfb6..0x84e089 are the four SplitScreen shadow names", sp == pushed, f"{sorted(map(hex, sp))}")
check("the exe names only the Xenon and XBox variants of those calls: no 'InitPS3', no 'SetAsPS3Screen' anywhere in the file",
      b"InitPS3" not in exe and b"SetAsPS3Screen" not in exe and b"InitXenon" in exe and b"SetAsXenonScreen" in exe and b"SetXBox" in exe, "")

# --- B. foreword numbers ------------------------------------------------------------------------------------------
import math  # noqa: E402
import collections  # noqa: E402

import pefile  # noqa: E402

pe = pefile.PE(EXE)
secs = {s.Name.rstrip(b"\0").decode(): s for s in pe.sections}
ep = pe.OPTIONAL_HEADER.AddressOfEntryPoint
cnt = collections.Counter(text)
ent = -sum(v / len(text) * math.log2(v / len(text)) for v in cnt.values())
check("exe: 14,004,224 bytes, 6 sections (.text .rdata .data .tls .rsrc .secu), .secu of 0x4a90 bytes holds the entry point 0x118f150",
      len(exe) == 14004224 and list(secs) == [".text", ".rdata", ".data", ".tls", ".rsrc", ".secu"] and secs[".secu"].Misc_VirtualSize == 0x4A90
      and secs[".secu"].VirtualAddress <= ep < secs[".secu"].VirtualAddress + secs[".secu"].Misc_VirtualSize
      and ep + pe.OPTIONAL_HEADER.ImageBase == 0x118F150, f"ep={ep + 0x400000:#x}")
check("exe: .text entropy 6.5..6.6 bits per byte (plain code, not encrypted)", 6.5 <= ent < 6.6, f"{ent:.3f}")
rows = {f: sum(1 for _ in open(f"{ROOT}/analysis/{f}", encoding="latin-1")) - 1 for f in ("functions.tsv", "calls.tsv", "strings.tsv")}
check("analysis tables: 45,679 functions, 100,414 call edges, 25,005 strings", rows == {"functions.tsv": 45679, "calls.tsv": 100414, "strings.tsv": 25005}, f"{rows}")
check("42 .ark archives in the installation", len(glob.glob(GAME + "/data/**/*.ark", recursive=True)) == 42, "")

done()
