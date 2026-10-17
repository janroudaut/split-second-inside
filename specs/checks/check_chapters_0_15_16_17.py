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

import pefile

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
sh_funcs = {func_of(x) for n in shadow for a in STR[n] for x in text_refs(a)}
check("all 16 per-console shadow names are referenced from code, and only from 0x84d850 and 0x84eef0", sh_funcs == {0x84D850, 0x84EEF0}
      and all(text_refs(a) for n in shadow for a in STR[n]), f"{sorted(map(hex, sh_funcs))}")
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
check("tools/formats/r0108.py: 64-bit values are two words, high word first; no big-endian read (no '>' format, 'big', byteswap, reversed slice)",
      "high word first" in r0 and not re.search(r"""['"][<>=@!]*>|\bbig\b|byteswap|swap|\[::-1\]|from_bytes""", r0), "")
check("the executable is an x86 PE (machine 0x14c), not a console image", pefile.PE(EXE).FILE_HEADER.Machine == 0x14C, "")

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

# --- B. Rust workspace (chapter 16) -------------------------------------------------------------------------------
CRATES = ["ssark", "hkx", "ss/ss-engine", "ss/ss-render", "ss/ss-native", "ss/ss-web"]
rs = [f for c in CRATES for f in glob.glob(f"{ROOT}/{c}/**/*.rs", recursive=True) if "/target/" not in f]
src = {f: open(f).read() for f in rs}
loc = sum(t.count("\n") for t in src.values())
tests = sum(t.count("#[test]") for t in src.values())
eng = sum(t.count("#[test]") for f, t in src.items() if "/ss-engine/" in f)
check("six Rust crates, 1,500..4,000 lines in all, 10..60 unit tests (4 in hkx, the rest mostly in ss-engine)",
      all(os.path.isfile(f"{ROOT}/{c}/Cargo.toml") for c in CRATES) and 1500 <= loc <= 4000
      and 10 <= tests <= 60 and sum(t.count("#[test]") for f, t in src.items() if "/hkx/" in f) == 4 and eng >= 10, f"{loc} lines, {tests} tests, ss-engine {eng}")
roots = [f for f in rs if re.search(r"/src/(lib|main)\.rs$|/src/bin/[^/]+\.rs$", f)]
check("every crate root (lib.rs, main.rs, src/bin/*.rs) carries #![forbid(unsafe_code)] and no source uses the unsafe keyword",
      len(roots) >= 8 and all("#![forbid(unsafe_code)]" in src[f] for f in roots)
      and not any(re.search(r"\bunsafe\b(?!_code)", t) for t in src.values()), f"{len(roots)} roots")
core = [t for f, t in src.items() if "/ss-engine/src/" in f or "/ss-render/src/" in f]
check("ss-engine and ss-render do no I/O: no std::fs, std::thread, Instant::now or SystemTime in their sources",
      len(core) >= 2 and not any(re.search(r"std::fs|std::thread|Instant::now|SystemTime", t) for t in core), f"{len(core)} files")
rc = open(ROOT + "/ss/ss-render/Cargo.toml").read()
check("ss-render depends on wgpu only (not ssark or ss-engine) and its only shader is the hard-coded triangle.wgsl",
      "ssark" not in rc and "ss-engine" not in rc and sorted(os.listdir(ROOT + "/ss/ss-render/src")) == ["lib.rs", "triangle.wgsl"], "")
check("ss/.tools holds the project-local wasm-bindgen (no global install)", os.path.isfile(ROOT + "/ss/.tools/bin/wasm-bindgen"), "")
reg = open(ROOT + "/docs/21-decision-registry.md").read()
rows = re.findall(r"^\| ([CB]\d+) \| .*? \| (.*?) \| .*\|$", reg.split("## Summary table")[1].split("\n---\n")[0], re.M)
st = collections.Counter("decided" if "decided" in x else "in progress" if "progress" in x else "result" if "result" in x else "inferred" if "inferred" in x
                         else "resolved" if "resolved" in x else "open" for _, x in rows)
check("decision registry: 16 entries (C1..C10, B1..B6): 8 decided, 1 in progress, 1 result, 1 inferred, 5 resolved, 0 open",
      [r for r, _ in rows] == ["C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8", "C9", "C10", "B1", "B2", "B3", "B4", "B5", "B6"]
      and dict(st) == {"decided": 8, "in progress": 1, "result": 1, "inferred": 1, "resolved": 5}, f"{dict(st)}")

# --- B. mistakes families (chapters 16 and 17) --------------------------------------------------------------------
log = open(ROOT + "/docs/mistakes.md").read()
nums = [int(n) for n in re.findall(r"^(\d+)\. ", log, re.M)]
fam = {int(a): b for a, b in (l.split("\t") for l in open(ROOT + "/specs/mistake_families.tsv").read().split("\n")[1:] if l)}
frozen = set(range(1, 136))
check("mistakes log: entries 1..135 are unique and contiguous; the family table classifies exactly those, once each",
      set(nums) >= frozen and len(nums) == len(set(nums)) and set(fam) == frozen and set(fam.values()) == {f"F{i}" for i in range(1, 7)},
      f"log max {max(nums)}, unclassified later entries: {sorted(set(nums) - frozen)}")
fc = collections.Counter(fam.values())
check("family counts F1..F6 = 21, 15, 41, 14, 9, 35", [fc[f"F{i}"] for i in range(1, 7)] == [21, 15, 41, 14, 9, 35], f"{dict(fc)}")


def chapter(name):
    f = f"{ROOT}/docs/review/{name}"
    return open(f).read() if os.path.isfile(f) else None


c16 = chapter("16-what-the-port-learned.md")
if c16:
    tab = {f"F{a}": int(b) for a, b in re.findall(r"^\| F(\d) [^|]*\((\d+)\) \|", c16, re.M)}
    pie = {f"F{a}": int(b) for a, b in re.findall(r'^\s+"F(\d) [^"]*" : (\d+)$', c16, re.M)}
    check("chapter 16: the family table (§5.2) and the pie chart carry the counts of the family file", tab == pie == dict(fc), f"{tab} {pie}")
    check("chapter 16 quotes 135 entries", "135 entries" in c16 and "135 entries" in c16.split("pie showData")[1][:200], "")

# --- B. cross references of the four chapters ---------------------------------------------------------------------
MINE = ["00-foreword.md", "15-platforms.md", "16-what-the-port-learned.md", "17-annexes.md"]
allchecks = {os.path.basename(f) for f in glob.glob(ROOT + "/specs/checks/check_*.py")}
for name in MINE:
    t = chapter(name)
    if t is None:
        check(f"{name} exists", False, "missing")
        continue
    cited = set(re.findall(r"check_[a-z0-9_]+\.py", t))
    links = [m for m in re.findall(r"\]\(([^)#\s]+)(?:#[^)]*)?\)", t) if not m.startswith("http")]
    bad_l = [m for m in links if not os.path.exists(os.path.normpath(os.path.join(ROOT, "docs/review", m)))]
    docs = set(re.findall(r"`docs/(\d\d)(?:[-`\s)]|$)", t))
    bad_d = [d for d in docs if not glob.glob(f"{ROOT}/docs/{d}-*.md")]
    check(f"{name}: cited checks exist ({len(cited)}), relative links resolve ({len(links)}), docs/NN notes exist ({len(docs)})",
          cited <= allchecks and not bad_l and not bad_d, f"missing checks {sorted(cited - allchecks)} links {bad_l} docs {bad_d}")
    nomermaid = [m for m in re.findall(r"^```mermaid", t, re.M)]
    check(f"{name}: has a 'What is not known yet' section and a mermaid diagram",
          re.search(r"^## .*[Ww]hat is not known yet", t, re.M) is not None and len(nomermaid) >= 1, f"{len(nomermaid)} diagrams")

NUM = lambda x: x.replace(",", "").replace(" ", "")
QUOTES = [("16-what-the-port-learned.md", "17,009", "docs/20-specs-and-checks.md"), ("16-what-the-port-learned.md", "492,992", "docs/20-specs-and-checks.md"),
          ("16-what-the-port-learned.md", "3,033", "docs/mistakes.md"), ("16-what-the-port-learned.md", "2,053", "docs/mistakes.md"),
          ("16-what-the-port-learned.md", "102,058", "docs/16-havok-packfiles.md"), ("16-what-the-port-learned.md", "833 MB", "docs/11-wasm-architecture.md"),
          ("16-what-the-port-learned.md", "12,346", "docs/17-irds-r0108-formats.md"), ("16-what-the-port-learned.md", "11,385", "docs/17-irds-r0108-formats.md"),
          ("16-what-the-port-learned.md", "3,899", "docs/17-irds-r0108-formats.md"), ("16-what-the-port-learned.md", "1,274", "docs/17-irds-r0108-formats.md"),
          ("16-what-the-port-learned.md", "1,271", "specs/checks/check_cxf_links.py"), ("15-platforms.md", "37,184,384", "specs/checks/check_audio.py"),
          ("15-platforms.md", "7,838", "specs/checks/check_audio.py"), ("15-platforms.md", "121,823", "specs/checks/check_audio.py"),
          ("15-platforms.md", "11,385", "docs/17-irds-r0108-formats.md")]
for ch, n, srcf in QUOTES:
    t = chapter(ch)
    if t is None:
        continue
    ok = NUM(n) in NUM(t) and NUM(n) in NUM(open(f"{ROOT}/{srcf}").read())
    check(f"{ch} quotes {n}, which is in {srcf}", ok, "")

# --- B. chapter 17: annex tables ----------------------------------------------------------------------------------
c17 = chapter("17-annexes.md")
if c17:
    sec = lambda n: c17.split(f"\n## {n}.")[1].split("\n## ")[0]
    rows3 = re.findall(r"^\| `(check_[a-z0-9_]+\.py)` \| (.+?) \| (.+?) \|$", sec(3), re.M)
    listed = {r[0] for r in rows3}
    mt = os.path.getmtime(f"{ROOT}/docs/review/17-annexes.md")
    late = {c for c in allchecks - listed if os.path.getmtime(f"{ROOT}/specs/checks/{c}") > mt}
    check("annex §3 lists every file of specs/checks/ once (a file newer than the chapter is reported, not failed), each with a claim and a chapter",
          len(rows3) == len(listed) and listed <= allchecks and (allchecks - listed) <= late and all(len(r[1]) > 20 and r[2] for r in rows3),
          f"{len(listed)} listed of {len(allchecks)}; late {sorted(late)}")
    readme = open(ROOT + "/specs/README.md").read()
    rr = re.findall(r"^\| `check_", readme, re.M)
    check("specs/README.md lists fewer checks than the folder holds (the annex lists them all)", 17 <= len(rr) < len(allchecks), f"{len(rr)} rows, {len(allchecks)} files")

    # addresses
    rows2 = re.findall(r"^\| `(0x[0-9a-f]+)` \| (.+?) \| ([\d, ]+) \|$", sec(2), re.M)
    chap_files = {}
    for f in glob.glob(ROOT + "/docs/review/[0-9][0-9]-*.md"):
        chap_files[int(os.path.basename(f)[:2])] = open(f).read()
    bad = [(a, n) for a, _, cs in rows2 for n in map(int, cs.split(",")) if n not in chap_files or not re.search(r"0x0*" + a[2:] + r"\b", chap_files[n])]
    check(f"annex §2: {len(rows2)} addresses, each present in every chapter listed beside it, none twice",
          len(rows2) >= 40 and not bad and len({r[0] for r in rows2}) == len(rows2), f"{bad[:3]}")
    FROZEN = [3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 15]
    cited = collections.defaultdict(set)
    for n in FROZEN:
        for a in set(re.findall(r"0x[0-9a-f]{6}\b", chap_files[n])):
            v = int(a, 16)
            if 0x401000 <= v < 0xD8E000 and v & 0xFFF:
                cited[a].add(n)
    missing = sorted(a for a, ns in cited.items() if len(ns) >= 3 and a not in {r[0] for r in rows2})
    check("annex §2 lists every code or data address cited in three or more of the chapters 3 to 13 and 15", not missing, f"missing {missing}")

    # glossary
    corpus = "\n".join(open(f).read() for f in glob.glob(ROOT + "/docs/*.md") + glob.glob(ROOT + "/docs/review/*.md") if not f.endswith("17-annexes.md")).lower()
    terms = []
    for t, _, _ in re.findall(r"^\| (.+?) \| (.+?) \| (.+?) \|$", sec(1), re.M)[1:]:
        terms += [x.strip().strip("`").lower() for x in t.split(" / ")]
    absent = [t for t in terms if t not in corpus]
    check(f"annex §1: {len(terms)} glossary terms, each occurring in another document of the review or the notes", len(terms) >= 50 and not absent, f"absent {absent}")
    names = [re.match(r"\| (.+?) \|", l).group(1).strip("`").lower() for l in sec(1).split("\n") if l.startswith("| ") and not l.startswith("| Term") and not l.startswith("|---")]
    check("annex §1 is alphabetical (ignoring dots and backticks)", [n.replace(".", "") for n in names] == sorted(n.replace(".", "") for n in names), "")

    # mistakes
    gen = subprocess.run(["python3", ROOT + "/tools/review_annex.py"], capture_output=True, text=True).stdout
    blk = c17.split("<!-- mistakes-index:begin -->\n")[1].split("<!-- mistakes-index:end -->")[0]
    check("annex §4: the lists equal the output of tools/review_annex.py (families file x mistakes log)", blk == gen and len(gen) > 3000, f"{len(blk)} vs {len(gen)} chars")
    tab4 = {f"F{a}": int(b) for a, b in re.findall(r"^\| F(\d) [^|]*\| (\d+) \|", sec(4), re.M)}
    inlist = collections.Counter(re.findall(r"^- (\d+)\. ", blk, re.M))
    check("annex §4: the family table counts equal the family file and every entry 1..135 is listed once",
          tab4 == dict(fc) and sorted(map(int, inlist)) == list(range(1, 136)) and max(inlist.values()) == 1, f"{tab4}")
    for n, srcf in (("37,113", "specs/README.md"), ("1,302", "specs/README.md"), ("492,992", "specs/README.md"), ("2,053", "specs/README.md"),
                    ("1,271", "specs/checks/check_cxf_links.py"), ("3,899", "docs/17-irds-r0108-formats.md"), ("1,274", "docs/17-irds-r0108-formats.md"),
                    ("11,385", "docs/17-irds-r0108-formats.md"), ("36,987", "specs/README.md")):
        check(f"17-annexes.md quotes {n}, which is in {srcf}", NUM(n) in NUM(c17) and NUM(n) in NUM(open(f"{ROOT}/{srcf}").read()), "")

done()
